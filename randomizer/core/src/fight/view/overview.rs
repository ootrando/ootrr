use super::{graph_in, module_name, MODULE_END};
use crate::ainb::Ainb;
use crate::byml::{Byml as By, Node as Nd};
use crate::custom_enemies::pack as pk;
use crate::difficulty::size_shapes::unwork;
use crate::fight::apply::{COUNTER, LIFE, SEQ, SIGHT};
use crate::fight::recipe::{Change, Mode, Recipe};
use crate::json::Json as J;
use crate::sarc::Entry;

const LATER_CARD: (&str, &str) = ("Opening this card", "later version");

struct Val {
    name: &'static str,
    unit: &'static str,
    file: &'static str,
    paths: &'static [&'static str],
    flip: bool,
}

const fn v(name: &'static str, unit: &'static str, file: &'static str, paths: &'static [&'static str]) -> Val {
    Val { name, unit, file, paths, flip: false }
}

const fn down(name: &'static str, unit: &'static str, paths: &'static [&'static str]) -> Val {
    Val { name, unit, file: SIGHT, paths, flip: true }
}

const NOTICES: [Val; 6] = [
    v("Sees Link from", "m", SIGHT, &["SightParam/DiscoverHorizontalRange"]),
    v("Sees to each side", "\u{b0}", SIGHT, &["SightParam/DiscoverAngle"]),
    v("Sees up to", "m above", SIGHT, &["SightParam/DiscoverVerticalRangeMax", "SightParam/DiscoverVerticalCloseRangeMax"]),
    down("Sees down to", "m below", &["SightParam/DiscoverVerticalRangeMin", "SightParam/DiscoverVerticalCloseRangeMin"]),
    v("Walls block his view", "", SIGHT, &["SightParam/IsCastRayForSightOcclusion"]),
    v("Senses Link without seeing him", "m", SIGHT, &["IntuitionParam/Range"]),
];

const LOSES: [Val; 4] = [
    v("Loses sight of Link at", "m", SIGHT, &["SightParam/TrackHorizontalRange"]),
    v("Or above him by", "m", SIGHT, &["SightParam/TrackVerticalRangeMax", "SightParam/TrackVerticalCloseRangeMax"]),
    down("Or below him by", "m", &["SightParam/TrackVerticalRangeMin", "SightParam/TrackVerticalCloseRangeMin"]),
    v("Gives up after", "", COUNTER, &["CounterDefine/Brain_LoseSightOfTarget/Setting/Default/Counter"]),
];

const STUNNED: [Val; 4] = [
    v("Hookshot stuns him", "", SEQ, &["InterruptSeqParam/IsInterruptHookshot"]),
    v("Light stuns him", "", SEQ, &["InterruptSeqParam/IsInterruptLightChemical"]),
    v("Fire stops him", "", SEQ, &["InterruptSeqParam/IsInterruptCombust"]),
    v("Ice stops him", "", SEQ, &["InterruptSeqParam/IsInterruptFrozen"]),
];

const DYING: [Val; 1] = [v("Life", "", LIFE, &["MaxLife"])];

struct St {
    id: &'static str,
    title: &'static str,
    kind: &'static str,
    says: &'static str,
    open: Option<&'static str>,
    vals: &'static [Val],
    ro: &'static [(&'static str, &'static str)],
}

const STATES: [St; 6] = [
    St { id: "appears", title: "He appears", kind: "lock", says: "The map loads, or he is made.", open: None, vals: &[], ro: &[] },
    St { id: "waiting", title: "Waiting", kind: "wait", says: "Stands still and watches for Link. He never wanders: he has no way to walk.", open: None, vals: &[], ro: &[("Game's name", "Wait"), LATER_CARD] },
    St { id: "fight", title: "Fight", kind: "act", says: "What he does about Link. You edit this.", open: Some("fight"), vals: &[], ro: &[("Game's name", "LandBattle")] },
    St { id: "hit", title: "Hit", kind: "lock", says: "Flinches, when a hit does not kill him.", open: None, vals: &[], ro: &[LATER_CARD] },
    St { id: "stunned", title: "Stunned", kind: "lock", says: "Stands dazed, then goes on.", open: None, vals: &STUNNED, ro: &[LATER_CARD] },
    St { id: "dying", title: "Dying", kind: "lock", says: "His life is gone.", open: None, vals: &DYING, ro: &[LATER_CARD] },
];

struct Ar {
    id: &'static str,
    from: &'static str,
    to: &'static str,
    title: Option<&'static str>,
    says: Option<&'static str>,
    vals: &'static [Val],
    ro: &'static [(&'static str, &'static str)],
}

const ARROWS: [Ar; 3] = [
    Ar { id: "begins", from: "appears", to: "waiting", title: None, says: None, vals: &[], ro: &[] },
    Ar { id: "notices", from: "waiting", to: "fight", title: Some("Notices Link"), says: Some("Waiting goes to Fight when Link is inside all of these, or close enough to be sensed."), vals: &NOTICES, ro: &[] },
    Ar {
        id: "loses",
        from: "fight",
        to: "waiting",
        title: Some("Loses Link"),
        says: Some("Fight goes back to Waiting when any of these is true. He finishes the swing he is in first."),
        vals: &LOSES,
        ro: &[("Link leaves his territory", "set where he is placed"), ("Link leaves the room", "in dungeons")],
    },
];

pub struct Files<'a>([(&'static str, Option<&'a [u8]>); 4]);

impl Files<'_> {
    fn stored(&self, w: &Val) -> (J, f64) {
        let j: J = base_value(self.0.iter().find(|x| x.0 == w.file).and_then(|x| x.1), w.paths[0]);
        let scale: f64 = if w.flip && j.as_f64().is_some_and(|x| x < 0.0) { -1.0 } else { 1.0 };
        (j, scale)
    }
}

fn walk<'a>(root: &'a Nd, path: &str) -> Option<&'a Nd> {
    path.split('/').try_fold(root, |n, s| n.get(s))
}

fn json_of(n: &Nd) -> J {
    match n {
        Nd::Bool(b) => J::Bool(*b),
        Nd::I32(v) => J::Int(i64::from(*v)),
        Nd::U32(v) => J::Int(i64::from(*v)),
        Nd::I64(v) => J::Int(*v),
        Nd::F32(v) => J::Num((f64::from(*v) * 10000.0).round() / 10000.0),
        Nd::F64(v) => J::Num(*v),
        Nd::Str(s) => J::from(s.as_str()),
        _ => J::Null,
    }
}

fn base_value(file: Option<&[u8]>, path: &str) -> J {
    let Some(raw) = file else {
        return J::Null;
    };
    match By::parse(raw) {
        Ok(y) => walk(&y.root, path).map_or(J::Null, json_of),
        Err(_) => J::Null,
    }
}

fn changed<'a>(r: &'a Recipe, file: &str, path: &str) -> Option<&'a J> {
    r.changes.iter().rev().find_map(|c| match c {
        Change::Data { file: f, path: p, mode: Mode::Set, to: Some(t) } if f == file && p == path => Some(t),
        _ => None,
    })
}

fn entry<'a>(es: &'a [Entry], name: &str) -> Option<&'a [u8]> {
    es.iter().find(|e| e.name == name).map(|e| e.data.as_slice())
}

fn refd<'a>(es: &'a [Entry], from: Option<&[u8]>, path: &str) -> Option<&'a [u8]> {
    let y: By = By::parse(from?).ok()?;
    let r: &str = path.split('/').try_fold(&y.root, |n, s| n.get(s))?.as_str()?;
    let p: String = r.strip_prefix('?').map_or_else(|| unwork(r), |s| Some(s.to_string()))?;
    entry(es, &p)
}

pub fn files<'a>(es: &'a [Entry], base: &str) -> Files<'a> {
    let actor: Option<&[u8]> = entry(es, &pk::actor_file(base));
    let bsa: Option<&[u8]> = refd(es, actor, "Components/BSARef");
    let sched: Option<&[u8]> = refd(es, bsa, "SchedulerParamPath");
    let life: Option<&[u8]> = refd(es, actor, "Components/LifeRef");
    Files([
        (SIGHT, entry(es, &pk::perception_file(base))),
        (COUNTER, refd(es, actor, "Components/GeneralCounterRef")),
        (SEQ, refd(es, sched, SEQ)),
        (LIFE, refd(es, life, LIFE)),
    ])
}

fn times(j: &J, s: f64) -> J {
    match j {
        J::Num(f) => J::Num(f * s + 0.0),
        J::Int(i) if s < 0.0 => J::Int(-i),
        _ => j.clone(),
    }
}

fn value(w: &Val, fs: &Files, r: &Recipe) -> J {
    let (stored, scale): (J, f64) = fs.stored(w);
    let now: Option<&J> = w.paths.iter().find_map(|p| changed(r, w.file, p));
    let base: J = times(&stored, scale);
    J::obj()
        .with("name", J::from(w.name))
        .with("unit", J::from(w.unit))
        .with("value", now.map_or_else(|| base.clone(), |n| times(n, scale)))
        .with("base", base)
        .with("changed", J::Bool(now.is_some()))
        .with("not_tried", J::Bool(true))
        .with("tried", J::from("no"))
        .with("scale", J::Num(scale))
        .with("set", J::obj().with("file", J::from(w.file)).with("paths", J::strs(w.paths.iter().copied())))
        .with("read_only", J::Null)
}

pub struct Told {
    pub place: &'static str,
    pub name: &'static str,
    pub unit: &'static str,
    pub was: J,
    pub scale: f64,
    pub twin: bool,
}

pub fn told(fs: &Files, r: &Recipe, file: &str, path: &str) -> Option<Told> {
    let (place, w): (&'static str, &'static Val) = STATES.iter().map(|s| (s.title, s.vals)).chain(ARROWS.iter().map(|a| (a.title.unwrap_or_default(), a.vals))).find_map(|(t, vs)| vs.iter().find(|w| w.file == file && w.paths.contains(&path)).map(|w| (t, w)))?;
    let (was, scale): (J, f64) = fs.stored(w);
    let twin: bool = w.paths[0] != path && changed(r, file, w.paths[0]).is_some_and(|x| Some(x) == changed(r, file, path));
    Some(Told { place, name: w.name, unit: w.unit, was, scale, twin })
}

fn rows(ro: &[(&str, &str)]) -> J {
    J::Arr(ro.iter().map(|(n, t)| J::obj().with("name", J::from(*n)).with("text", J::from(*t))).collect())
}

fn opt(s: Option<&str>) -> J {
    s.map_or(J::Null, J::from)
}

fn stands(es: &[Entry], base: &str) -> Result<(), String> {
    let m: String = module_name(es)?;
    let stem: &str = m.trim_start_matches("AI/").trim_end_matches(MODULE_END);
    let wait: String = format!("{stem}.brain.wait.module");
    let land: String = format!("{stem}.brain.landbattle.module");
    let root: String = format!("{base}.brain.root");
    for (name, node, what) in [(&wait, None, "Waiting and Notices Link"), (&land, None, "Fight and Loses Link"), (&root, Some(0), "where Loses Link leads")] {
        let a: Ainb = graph_in(es, &format!("AI/{name}.ainb")).map_err(|e| format!("The overview shows {what} from {name}, and {e}"))?;
        if let Some(n) = node {
            if a.els.len() <= n {
                return Err(format!("The overview shows {what} from {name} node {n}, and it has no node {n}"));
            }
        }
    }
    Ok(())
}

pub fn json(es: &[Entry], fs: &Files, r: &Recipe, base: &str) -> J {
    let top: J = J::obj().with("id", J::from("overview")).with("title", J::from("Overview"));
    if let Err(e) = stands(es, base) {
        return top.with("error", J::from(e.as_str())).with("states", J::Arr(Vec::new())).with("arrows", J::Arr(Vec::new()));
    }
    let states: Vec<J> = STATES
        .iter()
        .map(|s| {
            J::obj()
                .with("id", J::from(s.id))
                .with("title", J::from(s.title))
                .with("kind", J::from(s.kind))
                .with("says", J::from(s.says))
                .with("open", opt(s.open))
                .with("values", J::Arr(s.vals.iter().map(|w| value(w, fs, r)).collect()))
                .with("read_only", rows(s.ro))
        })
        .collect();
    let arrows: Vec<J> = ARROWS
        .iter()
        .map(|a| {
            J::obj()
                .with("id", J::from(a.id))
                .with("from", J::from(a.from))
                .with("to", J::from(a.to))
                .with("title", opt(a.title))
                .with("says", opt(a.says))
                .with("values", J::Arr(a.vals.iter().map(|w| value(w, fs, r)).collect()))
                .with("read_only", rows(a.ro))
        })
        .collect();
    top.with("error", J::Null).with("states", J::Arr(states)).with("arrows", J::Arr(arrows))
}
