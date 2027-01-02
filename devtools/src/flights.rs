use std::path::{Path as P, PathBuf as PB};

use ootrr_core::bfevfl::flow::Kind;
use ootrr_core::bfevfl::{Actor, Bf, Flow, Val};
use ootrr_core::byml::Node;
use ootrr_core::error::{Error as E, Res};
use ootrr_core::fres::path::{distance, land, moved, take_off};
use ootrr_core::fres::scene::{Flight, LOCATOR, Pose, View, anchor, flight, poses, views};
use ootrr_core::json::{Json, parse};
use ootrr_web::body;
use ootrr_web::error::{Fail, Hr};

use crate::audit::land_for;
use crate::body::{HIDDEN, VOID};
use crate::files::Files;
use crate::land::Land;
use crate::library::Library;
use crate::mat::{V3, add, len, mul, sub};
use crate::names::Names;
use crate::solid::{Hit, Solid, unit};

pub const FILE: &str = "owl-flight-drafts.json";
const TOP_SPEED: f64 = 0.45;
const SPEED_SLACK: f64 = 0.005;
const LOW: f64 = 1.5;
const DROP_SLACK: f64 = 0.5;
const REACH: f64 = 1000.0;
const HOLD: usize = 60;
const BLEND: usize = 120;
const EVERY: usize = 2;
const STILL: f64 = 0.02;
const NEAR_STEP: f64 = 25.0;
const MOST_POINTS: usize = 64;
const MOST_LABEL: usize = 60;
const FAR: f64 = 20000.0;
const MOST_PASSED: usize = 32;
const WAYS: [V3; 6] = [[0.0, -1.0, 0.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0]];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Sort {
    Exit,
    Landing,
}

struct Spec {
    id: &'static str,
    label: &'static str,
    map: &'static str,
    sort: Sort,
    rest: f64,
}

const GAME: [Spec; 4] = [
    Spec { id: "Dm_DeathMtTrail_0030", label: "Death Mountain Trail takeoff", map: "DeathMountainTrail_Child", sort: Sort::Exit, rest: 0.0 },
    Spec { id: "Dm_DeathMtTrail_0035", label: "Kakariko Village landing", map: "KakarikoVillage_Child", sort: Sort::Landing, rest: -0.13 },
    Spec { id: "Dm_LakeHrl_0010", label: "Lake Hylia takeoff", map: "HyruleField_Child", sort: Sort::Exit, rest: 0.0 },
    Spec { id: "Dm_LakeHrl_0011", label: "Hyrule Field landing", map: "HyruleField_Child", sort: Sort::Landing, rest: 2.983 },
];

struct Scene {
    path: Flight,
    cut: Option<usize>,
    anchor: V3,
}

#[derive(Clone, Debug, PartialEq)]
struct Draft {
    id: String,
    label: String,
    map: String,
    sort: Sort,
    template: String,
    way: Vec<V3>,
}

struct Shown {
    id: String,
    label: String,
    map: String,
    sort: Sort,
    template: Option<String>,
    way: Vec<V3>,
    scene: Scene,
}

struct Metrics {
    length: f64,
    max_speed: f64,
    avg_speed: f64,
    min_gradient: f64,
    max_gradient: f64,
}

struct Range {
    who: &'static str,
    from: usize,
    to: usize,
    least: f64,
    grounded: bool,
}

impl Sort {
    fn text(self) -> &'static str {
        match self {
            Sort::Exit => "exit",
            Sort::Landing => "landing",
        }
    }

    fn of(t: &str) -> Option<Sort> {
        [Sort::Exit, Sort::Landing].into_iter().find(|s| s.text() == t)
    }

    fn template(self) -> &'static str {
        match self {
            Sort::Exit => GAME[0].id,
            Sort::Landing => GAME[1].id,
        }
    }
}

fn num(v: f64) -> Json {
    Json::Num((v * 1000.0).round() / 1000.0)
}

fn fine(v: f64) -> Json {
    Json::Num((v * 100_000.0).round() / 100_000.0)
}

fn point(v: V3) -> Json {
    Json::Arr(v.iter().map(|x| num(*x)).collect())
}

fn turn(v: V3) -> Json {
    Json::Arr(v.iter().map(|x| fine(*x)).collect())
}

fn whole(v: usize) -> Json {
    Json::Int(i64::try_from(v).unwrap_or(i64::MAX))
}

fn base(fs: &mut Files, id: &str) -> Res<[f32; 3]> {
    let n: Node = fs.view(&format!("Event/EventSetting/EventSettingComponent/GameEventBaseSetting/{id}.game__event__GameEventBaseSetting.bgyml"))?;
    anchor(&n)
}

fn place(v: Option<&Val>) -> Option<[f32; 3]> {
    match v {
        Some(Val::Floats(f)) => f.as_slice().try_into().ok(),
        _ => None,
    }
}

fn wide(v: [f32; 3]) -> V3 {
    v.map(f64::from)
}

fn exit(fs: &mut Files, id: &str) -> Res<Scene> {
    let at: [f32; 3] = base(fs, id)?;
    let owl: Vec<u8> = fs.read_zs(&format!("Model/{id}_Npc_U_Kaepora.anim.bfres.zs"))?;
    let link: Vec<u8> = fs.read_zs(&format!("Model/{id}_Player_Child.anim.bfres.zs"))?;
    let camera: Vec<u8> = fs.read_zs(&format!("CameraAnimation/{id}.camera.bfres.zs"))?;
    Ok(Scene { path: flight(&owl, &link, &camera, at)?, cut: None, anchor: wide(at) })
}

fn bound(bf: &Bf, who: &str) -> Option<String> {
    let f: &Flow = bf.flows.first()?;
    f.events.iter().find_map(|e| {
        let Kind::Action { actor, act, params: Some(p), .. } = &e.kind else { return None };
        let a: &Actor = f.actors.get(usize::from(*actor))?;
        if !a.name.starts_with(who) || !a.actions.get(usize::from(*act))?.starts_with("EventTriggerModelBind") {
            return None;
        }
        match p.get("InstanceName") {
            Some(Val::Str(s)) => Some(s.clone()),
            _ => None,
        }
    })
}

fn stands(bf: &Bf, by: V3) -> Option<V3> {
    let f: &Flow = bf.flows.first()?;
    let all = f.events.iter().filter_map(|e| {
        let Kind::Action { actor, act, params: Some(p), .. } = &e.kind else { return None };
        let a: &Actor = f.actors.get(usize::from(*actor))?;
        if a.actions.get(usize::from(*act))? != "EventPlayerWarpToTargetPosAndRot" {
            return None;
        }
        place(p.get("Position")).map(wide)
    });
    all.min_by(|a, b| distance(*a, by).total_cmp(&distance(*b, by)))
}

fn landing(fs: &mut Files, id: &str) -> Res<Scene> {
    let at: [f32; 3] = base(fs, id)?;
    let bf: Bf = Bf::parse(&fs.read_zs(&format!("Event/EventFlow/{id}.bfevfl.zs"))?)?;
    let spot = |who: &str| -> Res<[f32; 3]> {
        let name: String = bound(&bf, who).ok_or_else(|| E::Msg(format!("{id}: {who} is bound to no locator")))?;
        let own: Option<[f32; 3]> = bf.flows[0].actors.iter().find(|a| a.sub == name).and_then(|a| a.params.as_ref()).and_then(|p| place(p.get("Position")));
        Ok(own.unwrap_or(at))
    };
    let (owl_at, link_at): ([f32; 3], [f32; 3]) = (spot("Npc_Kaepora")?, spot("Player_Event")?);
    let b: Vec<u8> = fs.read_zs(&format!("Model/{id}_Dm_Locator.anim.bfres.zs"))?;
    let c: Vec<u8> = fs.read_zs(&format!("CameraAnimation/{id}.camera.bfres.zs"))?;
    let mut owl: Vec<Pose> = poses(&b, 0, LOCATOR, owl_at)?;
    let mut link: Vec<Pose> = poses(&b, 1, LOCATOR, link_at)?;
    let mut camera: Vec<View> = views(&c, 0, at)?;
    let n: usize = owl.len().min(link.len()).min(camera.len());
    owl.truncate(n);
    link.truncate(n);
    camera.truncate(n);
    let away: Vec<Pose> = poses(&b, 2, LOCATOR, owl_at)?;
    let after: Vec<View> = views(&c, 1, at)?;
    let (Some(last), Some(gone)) = (link.last().copied(), away.last().copied()) else {
        return Err(E::Msg(format!("{id}: the landing has no frames")));
    };
    let stood: Pose = Pose { pos: stands(&bf, last.pos).unwrap_or(last.pos), rot: last.rot };
    owl.extend((0..after.len()).map(|i| away.get(i).copied().unwrap_or(gone)));
    link.extend(std::iter::repeat_n(stood, after.len()));
    camera.extend(after);
    Ok(Scene { path: Flight { owl, link, camera }, cut: Some(n), anchor: wide(at) })
}

fn game(fs: &mut Files, id: &str) -> Res<Scene> {
    let s: &Spec = GAME.iter().find(|s| s.id == id).ok_or_else(|| E::Msg(format!("{id} is not an owl flight of the game")))?;
    match s.sort {
        Sort::Exit => exit(fs, id),
        Sort::Landing => landing(fs, id),
    }
}

fn takeoff(old: &Scene, way: &[V3]) -> Res<Scene> {
    Ok(Scene { path: take_off(&old.path, way, HOLD, BLEND)?, cut: None, anchor: way[0] })
}

fn split(f: &Flight, at: usize) -> (Flight, Flight) {
    let part = |r: std::ops::Range<usize>| Flight { owl: f.owl[r.clone()].to_vec(), link: f.link[r.clone()].to_vec(), camera: f.camera[r].to_vec() };
    (part(0..at), part(at..f.owl.len()))
}

fn dropoff(old: &Scene, way: &[V3]) -> Res<Scene> {
    let cut: usize = old.cut.filter(|c| *c > 1 && *c < old.path.owl.len()).ok_or_else(|| E::Msg("the game's landing has no second shot".to_string()))?;
    let (come, leave): (Flight, Flight) = split(&old.path, cut);
    let (mut path, turned): (Flight, f64) = land(&come, way)?;
    let (from, to): (V3, V3) = (come.owl[cut - 1].pos, path.owl[cut - 1].pos);
    let rest: Flight = moved(&leave, turned, from, to);
    let at: View = View { pos: old.anchor, look: old.anchor, fov: 0.0, twist: 0.0 };
    let base: Flight = moved(&Flight { owl: Vec::new(), link: Vec::new(), camera: vec![at] }, turned, from, to);
    path.owl.extend(rest.owl);
    path.link.extend(rest.link);
    path.camera.extend(rest.camera);
    Ok(Scene { path, cut: Some(cut), anchor: base.camera[0].pos })
}

fn drawn(fs: &mut Files, d: &Draft) -> Res<Shown> {
    let old: Scene = game(fs, &d.template)?;
    let scene: Scene = match d.sort {
        Sort::Exit => takeoff(&old, &d.way)?,
        Sort::Landing => dropoff(&old, &d.way)?,
    };
    Ok(Shown { id: d.id.clone(), label: d.label.clone(), map: d.map.clone(), sort: d.sort, template: Some(d.template.clone()), way: d.way.clone(), scene })
}

fn vanilla(fs: &mut Files, s: &Spec) -> Res<Shown> {
    Ok(Shown { id: s.id.to_string(), label: s.label.to_string(), map: s.map.to_string(), sort: s.sort, template: None, way: Vec::new(), scene: game(fs, s.id)? })
}

fn steps(s: &Scene) -> Vec<(f64, f64)> {
    let p: &[Pose] = &s.path.owl;
    let one = |i: usize| -> (f64, f64) {
        let d: V3 = sub(p[i].pos, p[i - 1].pos);
        let v: f64 = len(d);
        (v, if v < STILL { 0.0 } else { d[1].atan2(d[0].hypot(d[2])).to_degrees() })
    };
    (0..p.len())
        .map(|i| {
            let first: bool = i == 0 || Some(i) == s.cut;
            let k: usize = if first { i + 1 } else { i };
            if k < p.len() { one(k) } else { (0.0, 0.0) }
        })
        .collect()
}

fn metrics(s: &Scene, all: &[(f64, f64)]) -> Metrics {
    let real: Vec<(f64, f64)> = all.iter().enumerate().filter(|(i, _)| *i > 0 && s.cut.is_none_or(|c| *i < c)).map(|(_, v)| *v).collect();
    let length: f64 = real.iter().map(|v| v.0).sum();
    let tilt: Vec<f64> = real.iter().filter(|v| v.0 >= STILL).map(|v| v.1).collect();
    let min: f64 = tilt.iter().copied().reduce(f64::min).unwrap_or(0.0);
    let max: f64 = tilt.iter().copied().reduce(f64::max).unwrap_or(0.0);
    Metrics { length, max_speed: real.iter().map(|v| v.0).fold(0.0, f64::max), avg_speed: length / real.len().max(1) as f64, min_gradient: min, max_gradient: max }
}

fn frame(s: &Scene, i: usize, step: (f64, f64)) -> Json {
    let (o, l, c): (&Pose, &Pose, &View) = (&s.path.owl[i], &s.path.link[i], &s.path.camera[i]);
    Json::obj()
        .with("f", whole(i))
        .with("owl", Json::obj().with("pos", point(o.pos)).with("rot", turn(o.rot)))
        .with("link", Json::obj().with("pos", point(l.pos)))
        .with("camera", Json::obj().with("pos", point(c.pos)).with("look", point(c.look)).with("fov", fine(c.fov)).with("twist", fine(c.twist)))
        .with("speed", fine(step.0))
        .with("gradient_deg", num(step.1))
}

fn show(v: &Shown) -> Json {
    let s: &Scene = &v.scene;
    let n: usize = s.path.owl.len();
    let all: Vec<(f64, f64)> = steps(s);
    let m: Metrics = metrics(s, &all);
    let kept = |i: usize| i % EVERY == 0 || i + 1 == n || s.cut.is_some_and(|c| i == c || i + 1 == c);
    let mut warnings: Vec<String> = Vec::new();
    if m.max_speed > TOP_SPEED + SPEED_SLACK {
        warnings.push(format!("top speed {:.3} units a frame is over the game's {TOP_SPEED}", m.max_speed));
    }
    Json::obj()
        .with("id", v.id.as_str().into())
        .with("label", v.label.as_str().into())
        .with("map", v.map.as_str().into())
        .with("kind", v.sort.text().into())
        .with("vanilla", v.template.is_none().into())
        .with("template", v.template.as_deref().map_or(Json::Null, Json::from))
        .with("frames", whole(n))
        .with("cut", s.cut.map_or(Json::Null, whole))
        .with("anchor", point(s.anchor))
        .with(
            "metrics",
            Json::obj()
                .with("length", num(m.length))
                .with("max_speed", fine(m.max_speed))
                .with("avg_speed", fine(m.avg_speed))
                .with("min_gradient_deg", num(m.min_gradient))
                .with("max_gradient_deg", num(m.max_gradient)),
        )
        .with("warnings", Json::strs(warnings.iter().map(String::as_str)))
        .with("waypoints", Json::Arr(v.way.iter().map(|p| point(*p)).collect()))
        .with("samples", Json::Arr((0..n).filter(|i| kept(*i)).map(|i| frame(s, i, all[i])).collect()))
}

fn struck(s: &Solid, from: V3, dir: V3, max: f64) -> Option<Hit> {
    let mut gone: f64 = 0.0;
    for _ in 0..MOST_PASSED {
        if gone >= max {
            return None;
        }
        let mut h: Hit = s.ray(add(from, mul(dir, gone)), dir, max - gone, &[])?;
        h.far += gone;
        if h.flags & (HIDDEN | VOID) == 0 {
            return Some(h);
        }
        gone = h.far + 1e-3;
    }
    None
}

fn grounded(v: &Shown, who: &str, i: usize) -> bool {
    who != "camera"
        && match v.sort {
            Sort::Exit => i <= HOLD,
            Sort::Landing => v.scene.cut.is_some_and(|c| i >= c),
        }
}

fn clearance(lib: &mut Library, names: &Names, v: &Shown) -> Res<Json> {
    let mut ground: Land = land_for(lib, names, &v.map)?;
    let s: &Scene = &v.scene;
    let n: usize = s.path.owl.len();
    let tracks: [(&'static str, Vec<V3>); 3] = [
        ("owl", s.path.owl.iter().map(|p| p.pos).collect()),
        ("link", s.path.link.iter().map(|p| p.pos).collect()),
        ("camera", s.path.camera.iter().map(|p| p.pos).collect()),
    ];
    let mut hits: Vec<Json> = Vec::new();
    let mut ranges: Vec<Range> = Vec::new();
    let mut out: Json = Json::obj();
    let mut struck_any: bool = false;
    for (who, line) in &tracks {
        let mut near: Option<V3> = None;
        let mut least: Option<(f64, usize)> = None;
        for i in 0..n {
            let p: V3 = line[i];
            if near.is_none_or(|q| (p[0] - q[0]).hypot(p[2] - q[2]) > NEAR_STEP) {
                ground.near(lib, p[0], p[2]);
                near = Some(p);
            }
            let on: bool = grounded(v, who, i);
            if i > 0 && Some(i) != s.cut {
                let d: V3 = sub(p, line[i - 1]);
                if len(d) > 1e-6
                    && let Some(h) = struck(&ground.solid, line[i - 1], unit(d), len(d))
                {
                    struck_any |= !on;
                    hits.push(Json::obj().with("who", (*who).into()).with("frame", whole(i)).with("at", point(h.at)).with("grounded", on.into()));
                }
            }
            let down: Option<f64> = struck(&ground.solid, p, WAYS[0], REACH).map(|h| h.far);
            if let Some(f) = down.filter(|f| !on && least.is_none_or(|b| *f < b.0)) {
                least = Some((f, i));
            }
            let close: Option<f64> = WAYS.iter().filter_map(|w| struck(&ground.solid, p, *w, LOW)).map(|h| h.far).reduce(f64::min);
            if let Some(f) = close {
                match ranges.last_mut().filter(|r| r.who == *who && r.to + 1 == i && r.grounded == on) {
                    Some(r) => (r.to, r.least) = (i, r.least.min(f)),
                    None => ranges.push(Range { who, from: i, to: i, least: f, grounded: on }),
                }
            }
        }
        out.put(who, least.map_or(Json::Null, |l| Json::obj().with("least_ground", num(l.0)).with("frame", whole(l.1))));
    }
    let low: bool = ranges.iter().any(|r| !r.grounded);
    let mut notes: Vec<String> = ground.notes.clone();
    if let Some(why) = ground.solid.any_gap() {
        notes.push(format!("not all collision could be checked: {why}"));
    }
    if v.sort == Sort::Landing
        && let Some(p) = s.path.link.last()
    {
        let from: &str = v.template.as_deref().unwrap_or(&v.id);
        let rest: f64 = GAME.iter().find(|s| s.id == from).map_or(0.0, |s| s.rest);
        let gap: Option<f64> = struck(&ground.solid, add(p.pos, [0.0, 2.0, 0.0]), WAYS[0], REACH).map(|h| h.far - 2.0 - rest);
        out.put("drop_gap", gap.map_or(Json::Null, num));
        match gap {
            Some(g) if g.abs() > DROP_SLACK => notes.push(format!("Link lands {:.2} m too {} for the ground there", g.abs(), if g > 0.0 { "high" } else { "low" })),
            None => notes.push("there is no ground under Link's standing point".to_string()),
            _ => {}
        }
    }
    let lows: Vec<Json> = ranges.iter().map(|r| Json::obj().with("who", r.who.into()).with("from", whole(r.from)).with("to", whole(r.to)).with("least", num(r.least)).with("grounded", r.grounded.into())).collect();
    Ok(out
        .with("status", (if struck_any { "hit" } else if low { "low" } else { "clear" }).into())
        .with("limit", num(LOW))
        .with("hits", Json::Arr(hits))
        .with("low", Json::Arr(lows))
        .with("notes", Json::strs(notes.iter().map(String::as_str))))
}

fn draft_of(j: &Json) -> Hr<Draft> {
    let map: String = body::text(j, "map")?.to_string();
    let sort: Sort = Sort::of(body::text(j, "kind")?).ok_or_else(|| Fail::bad("kind must be exit or landing"))?;
    let template: String = body::opt_text(j, "template")?.filter(|t| !t.is_empty()).unwrap_or(sort.template()).to_string();
    if !GAME.iter().any(|s| s.id == template && s.sort == sort) {
        return Err(Fail::bad(&format!("{template} is not one of the game's {} flights", sort.text())));
    }
    let label: String = body::opt_text(j, "label")?.map(str::trim).filter(|t| !t.is_empty()).unwrap_or("Custom flight").to_string();
    if label.chars().count() > MOST_LABEL {
        return Err(Fail::bad(&format!("the name is over {MOST_LABEL} characters")));
    }
    let rows: &[Json] = j.get("waypoints").and_then(Json::as_arr).ok_or_else(|| Fail::bad("waypoints must be a list of [x, y, z]"))?;
    if rows.len() < 2 || rows.len() > MOST_POINTS {
        return Err(Fail::bad(&format!("a flight needs 2 to {MOST_POINTS} waypoints, not {}", rows.len())));
    }
    let mut way: Vec<V3> = Vec::with_capacity(rows.len());
    for (i, r) in rows.iter().enumerate() {
        let v: Vec<f64> = r.as_arr().unwrap_or(&[]).iter().filter_map(Json::as_f64).filter(|x| x.is_finite() && x.abs() <= FAR).collect();
        let p: V3 = v.try_into().ok().filter(|_| r.as_arr().is_some_and(|a| a.len() == 3)).ok_or_else(|| Fail::bad(&format!("waypoint {} is not [x, y, z]", i + 1)))?;
        way.push(p);
    }
    let slug: String = label.to_lowercase().split(|c: char| !c.is_ascii_alphanumeric()).filter(|s| !s.is_empty()).collect::<Vec<&str>>().join("-");
    let id: String = format!("draft-{}", if slug.is_empty() { "flight" } else { &slug });
    Ok(Draft { id, label, map, sort, template, way })
}

fn draft_json(d: &Draft) -> Json {
    Json::obj()
        .with("id", d.id.as_str().into())
        .with("label", d.label.as_str().into())
        .with("map", d.map.as_str().into())
        .with("kind", d.sort.text().into())
        .with("template", d.template.as_str().into())
        .with("waypoints", Json::Arr(d.way.iter().map(|p| point(*p)).collect()))
}

fn rows(file: &P) -> Hr<Vec<Json>> {
    if !file.is_file() {
        return Ok(Vec::new());
    }
    let bad = |why: &str| Fail::new(409, &format!("{} can't be read: {why}", file.display()));
    let text: String = std::fs::read_to_string(file).map_err(|e| bad(&e.to_string()))?;
    let j: Json = parse(&text).map_err(|e| bad(&e.to_string()))?;
    j.get("flights").and_then(Json::as_arr).map(<[Json]>::to_vec).ok_or_else(|| bad("it has no list of flights"))
}

fn save(file: &P, d: &Draft, replace: bool) -> Hr<()> {
    let mut all: Vec<Json> = rows(file)?;
    let at: Option<usize> = all.iter().position(|r| r.get("id").and_then(Json::as_str) == Some(d.id.as_str()));
    match at {
        Some(_) if !replace => return Err(Fail::new(409, &format!("a draft named {} is already saved", d.label))),
        Some(i) => all[i] = draft_json(d),
        None => all.push(draft_json(d)),
    }
    crate::gs::write(file, &Json::obj().with("flights", Json::Arr(all)))?;
    Ok(())
}

pub fn list(lib: &mut Library, file: Option<&P>) -> Hr<Json> {
    let mut out: Vec<Json> = Vec::new();
    for s in &GAME {
        out.push(show(&vanilla(&mut lib.fs, s)?));
    }
    let mut notes: Vec<String> = Vec::new();
    match file.map_or(Ok(Vec::new()), rows) {
        Ok(saved) => {
            for r in &saved {
                match draft_of(r).and_then(|d| Ok(drawn(&mut lib.fs, &d)?)) {
                    Ok(v) => out.push(show(&v)),
                    Err(e) => notes.push(format!("a saved draft can't be shown: {}", e.msg)),
                }
            }
        }
        Err(e) => notes.push(e.msg),
    }
    Ok(Json::obj()
        .with("top_speed", Json::Num(TOP_SPEED))
        .with("drafts", file.map_or(Json::Null, |f| f.to_string_lossy().as_ref().into()))
        .with("flights", Json::Arr(out))
        .with("notes", Json::strs(notes.iter().map(String::as_str))))
}

pub fn check(lib: &mut Library, names: &Names, file: Option<&P>, id: &str) -> Hr<Json> {
    let v: Shown = if let Some(s) = GAME.iter().find(|s| s.id == id) {
        vanilla(&mut lib.fs, s)?
    } else {
        let saved: Vec<Json> = file.map_or(Ok(Vec::new()), rows)?;
        let r: &Json = saved.iter().find(|r| r.get("id").and_then(Json::as_str) == Some(id)).ok_or_else(|| Fail::new(404, &format!("there is no owl flight {id}")))?;
        drawn(&mut lib.fs, &draft_of(r)?)?
    };
    Ok(Json::obj().with("id", id.into()).with("clearance", clearance(lib, names, &v)?))
}

pub fn wants_save(j: &Json) -> bool {
    j.get("save").and_then(Json::as_bool) == Some(true)
}

pub fn preview(lib: &mut Library, names: &Names, file: Option<&P>, j: &Json, keep: bool) -> Hr<Json> {
    let d: Draft = draft_of(j)?;
    lib.def(&d.map).map_err(|e| Fail::bad(&e.to_string()))?;
    let v: Shown = drawn(&mut lib.fs, &d).map_err(|e| Fail::bad(&e.to_string()))?;
    let c: Json = clearance(lib, names, &v)?;
    if keep {
        let f: &P = file.ok_or_else(|| Fail::new(409, "there is no folder to save drafts in: start with --longshot-mod or --data"))?;
        save(f, &d, j.get("replace").and_then(Json::as_bool) == Some(true))?;
    }
    Ok(show(&v).with("clearance", c).with("saved", keep.into()))
}

pub fn file(modkit: Option<&P>, data: Option<&P>) -> Option<PB> {
    let own: Option<PB> = modkit.map(|m| m.join("data")).filter(|d| d.is_dir());
    own.or_else(|| data.map(P::to_path_buf)).map(|d| d.join(FILE))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open() -> Option<Library> {
        let Some(p) = std::env::var_os(crate::opts::ENV).map(PB::from) else {
            println!("SKIPPED: the owl flights need the game files in OOTRR_ROMFS");
            return None;
        };
        Some(Library::open(Files::folder(&p).unwrap(), Vec::new()).unwrap())
    }

    fn n(j: &Json, k: &str) -> f64 {
        j.get(k).and_then(Json::as_f64).unwrap_or_else(|| panic!("{k}"))
    }

    fn arr<'a>(j: &'a Json, k: &str) -> &'a [Json] {
        j.get(k).and_then(Json::as_arr).unwrap_or_else(|| panic!("{k}"))
    }

    fn xyz(j: &Json, who: &str, k: &str) -> V3 {
        let v: Vec<f64> = arr(j.get(who).unwrap(), k).iter().filter_map(Json::as_f64).collect();
        v.try_into().unwrap()
    }

    fn ask(map: &str, kind: &str, label: &str, way: &[V3]) -> Json {
        Json::obj().with("map", map.into()).with("kind", kind.into()).with("label", label.into()).with("waypoints", Json::Arr(way.iter().map(|p| point(*p)).collect()))
    }

    fn brief(j: &Json) -> String {
        let c: &Json = j.get("clearance").unwrap();
        let ranges: String = arr(c, "low").iter().map(|r| format!(" {r}")).collect();
        format!(
            "{} metrics {} status {} owl {} link {} camera {} drop {:?} hits {} low{ranges} notes {} warnings {}",
            j.get("id").unwrap(), j.get("metrics").map_or(String::new(), Json::to_string), c.get("status").unwrap(), c.get("owl").unwrap(), c.get("link").unwrap(), c.get("camera").unwrap(),
            c.get("drop_gap").map(Json::to_string), arr(c, "hits").len(), c.get("notes").unwrap(), j.get("warnings").map_or(String::new(), Json::to_string)
        )
    }

    #[test]
    fn feat_the_four_flights_of_the_game_are_read_with_their_metrics() {
        let Some(mut lib) = open() else { return };
        let j: Json = list(&mut lib, None).unwrap();
        println!("{} bytes", j.to_string().len());
        let all: &[Json] = arr(&j, "flights");
        assert_eq!(all.len(), 4);
        for (v, (id, frames, cut)) in all.iter().zip([("Dm_DeathMtTrail_0030", 1100..1101, None), ("Dm_DeathMtTrail_0035", 600..800, Some(121)), ("Dm_LakeHrl_0010", 1401..1402, None), ("Dm_LakeHrl_0011", 400..600, Some(121))]) {
            assert_eq!(v.get("id").and_then(Json::as_str), Some(id));
            let count: usize = n(v, "frames") as usize;
            assert!(frames.contains(&count), "{id}: {count}");
            assert_eq!(v.get("cut").and_then(Json::as_i64), cut);
            let m: &Json = v.get("metrics").unwrap();
            println!("{id}: {count} frames {m} anchor {} warnings {}", v.get("anchor").unwrap(), v.get("warnings").unwrap());
            assert!(n(m, "length") > 15.0 && n(m, "max_speed") > 0.1 && n(m, "max_speed") >= n(m, "avg_speed"), "{id}");
            assert!(n(m, "min_gradient_deg") < n(m, "max_gradient_deg") && n(m, "min_gradient_deg") >= -90.0 && n(m, "max_gradient_deg") <= 90.0, "{id}");
            let s: &[Json] = arr(v, "samples");
            assert_eq!((n(&s[0], "f"), n(&s[s.len() - 1], "f") as usize + 1), (0.0, count), "{id}");
            for f in s {
                let c: &Json = f.get("camera").unwrap();
                assert!(n(c, "fov") > 0.1 && n(c, "fov") < 2.0, "{id}");
                assert!(distance(xyz(f, "camera", "pos"), xyz(f, "link", "pos")) < 200.0, "{id}: {f}");
            }
        }
        for (i, want) in [(0, 321.0), (2, 373.0)] {
            assert!((n(all[i].get("metrics").unwrap(), "length") - want).abs() < 2.0);
        }
        assert!(all.iter().all(|v| arr(v, "warnings").is_empty()));
    }

    #[test]
    fn feat_the_flights_of_the_game_are_checked_against_their_maps() {
        let Some(mut lib) = open() else { return };
        let names: Names = Names::load().unwrap();
        for s in &GAME {
            let j: Json = check(&mut lib, &names, None, s.id).unwrap();
            println!("{}", brief(&j));
            let c: &Json = j.get("clearance").unwrap();
            assert!(n(c.get("owl").unwrap(), "least_ground") > 0.0, "{}", s.id);
            assert_ne!(c.get("status").and_then(Json::as_str), Some("hit"), "{}", s.id);
            if s.sort == Sort::Landing {
                assert!(n(c, "drop_gap").abs() < 0.01, "{}: {}", s.id, n(c, "drop_gap"));
            }
        }
        assert_eq!(check(&mut lib, &names, None, "none").err().unwrap().status, 404);
    }

    #[test]
    fn feat_a_new_takeoff_and_a_new_landing_are_made_checked_and_saved() {
        let Some(mut lib) = open() else { return };
        let names: Names = Names::load().unwrap();
        let dir: PB = std::env::temp_dir().join(format!("ootrr-owl-drafts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f: PB = file(None, Some(&dir)).unwrap();
        let up: [V3; 6] = [[0.38, 209.94, -131.52], [20.0, 233.0, -62.0], [25.4, 234.9, -22.0], [14.0, 220.0, 18.0], [-14.0, 186.0, 56.0], [-74.31, 160.0, 114.28]];
        let a: Json = preview(&mut lib, &names, Some(&f), &ask("DeathMountainTrail_Child", "exit", "East climb", &up), false).unwrap();
        println!("{}", brief(&a));
        assert!(!f.exists());
        let s: &[Json] = arr(&a, "samples");
        assert_eq!(n(&a, "frames"), 1100.0);
        assert!(distance(xyz(&s[0], "owl", "pos"), up[0]) < 0.01 && distance(xyz(&s[s.len() - 1], "owl", "pos"), up[5]) < 0.01);
        let down: [V3; 4] = [[-60.0, 128.0, 62.0], [-58.0, 126.0, 72.0], [-54.0, 124.0, 84.0], [-48.67, 122.86, 94.93]];
        let ask_down: Json = ask("KakarikoVillage_Child", "landing", "Side drop", &down);
        let b: Json = preview(&mut lib, &names, Some(&f), &ask_down, true).unwrap();
        println!("{}", brief(&b));
        let s: &[Json] = arr(&b, "samples");
        let end: &Json = s.iter().find(|x| n(x, "f") == 120.0).unwrap();
        assert!(distance(xyz(&s[0], "owl", "pos"), down[0]) < 0.01 && distance(xyz(end, "owl", "pos"), down[3]) < 0.01);
        for j in [&a, &b] {
            let c: &Json = j.get("clearance").unwrap();
            assert!(["hit", "low", "clear"].contains(&c.get("status").and_then(Json::as_str).unwrap()));
            assert!(n(c.get("owl").unwrap(), "least_ground") > 0.0 && c.get("camera").is_some());
        }
        assert_eq!(preview(&mut lib, &names, Some(&f), &ask_down, true).err().unwrap().status, 409);
        preview(&mut lib, &names, Some(&f), &ask_down.with("replace", true.into()), true).unwrap();
        let all: Json = list(&mut lib, Some(&f)).unwrap();
        let last: &Json = &arr(&all, "flights")[4];
        assert_eq!((last.get("id").and_then(Json::as_str), arr(last, "waypoints").len(), arr(&all, "flights").len()), (Some("draft-side-drop"), 4, 5));
        let deep: [V3; 2] = [[-49.0, 90.0, 60.0], [-49.0, 140.0, 95.0]];
        let c: Json = preview(&mut lib, &names, None, &ask("KakarikoVillage_Child", "landing", "Through the ground", &deep), false).unwrap();
        println!("{}", brief(&c));
        assert_eq!(c.get("clearance").and_then(|c| c.get("status")).and_then(Json::as_str), Some("hit"));
        assert!(!arr(&c, "warnings").is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn feat_a_landing_flown_through_the_games_own_points_is_the_games_landing() {
        let Some(mut lib) = open() else { return };
        let old: Scene = game(&mut lib.fs, "Dm_DeathMtTrail_0035").unwrap();
        let way: Vec<V3> = (0..=120).step_by(10).map(|i| old.path.owl[i].pos).collect();
        let new: Scene = dropoff(&old, &way).unwrap();
        for i in [0, 120, 121, 720] {
            println!("frame {i}: camera off by {:.3}, look-at by {:.3}", distance(old.path.camera[i].pos, new.path.camera[i].pos), distance(old.path.camera[i].look, new.path.camera[i].look));
        }
        for (i, (a, b)) in old.path.owl.iter().zip(&new.path.owl).enumerate() {
            assert!(distance(a.pos, b.pos) < 0.15, "owl {i}: {:?} {:?}", a.pos, b.pos);
            assert!(distance(old.path.link[i].pos, new.path.link[i].pos) < 0.2, "Link {i}");
            assert!(distance(old.path.camera[i].pos, new.path.camera[i].pos) < 0.5, "camera {i}");
            assert!(distance(old.path.camera[i].look, new.path.camera[i].look) < 0.5, "look-at {i}");
        }
        assert!(distance(old.anchor, new.anchor) < 0.2);
    }

    #[test]
    fn feat_a_request_that_makes_no_flight_is_refused() {
        let two: [V3; 2] = [[0.0; 3], [1.0; 3]];
        assert_eq!(draft_of(&ask("A", "exit", "  My  Route! ", &two)).unwrap().id, "draft-my-route");
        for j in [
            ask("A", "sideways", "x", &two),
            ask("A", "exit", "x", &two[..1]),
            ask("A", "exit", "x", &[[0.0; 3], [1e9, 0.0, 0.0]]),
            ask("A", "exit", &"x".repeat(61), &two),
            ask("A", "exit", "x", &two).with("template", "Dm_LakeHrl_0011".into()),
            Json::obj().with("map", "A".into()).with("kind", "exit".into()),
        ] {
            assert_eq!(draft_of(&j).err().unwrap().status, 400, "{j}");
        }
    }
}
