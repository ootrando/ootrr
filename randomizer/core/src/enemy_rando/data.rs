use std::collections::{BTreeMap as Tree, HashMap as Map, HashSet as Set};
use std::sync::OnceLock as Once;

use crate::catalog::Catalog as Cat;
use crate::enemy_rando::gate_lock::{self as gl, Kind as Lk, Lock, Target, Why as Gw};
use crate::enemy_rando::points::{points, Point as Pt, Row};
use crate::enemy_rando::swap_why::Why as W;
use crate::error::{Error as E, Res};
use crate::json::{self as js, Json as J};
use crate::zs::Zs;

pub const KINDS: &str = include_str!("../../../../data/enemy_kinds.json");
pub const PLACEMENTS: &str = include_str!(concat!(env!("OUT_DIR"), "/enemy_placements.min.json"));
pub const GATES: &str = include_str!("../../../../data/gates.json");
pub const EXTRA_FILLS: [&[u8]; 10] = [
    include_bytes!("../../../../data/enemy_extras/0.tsv.zs"),
    include_bytes!("../../../../data/enemy_extras/1.tsv.zs"),
    include_bytes!("../../../../data/enemy_extras/2.tsv.zs"),
    include_bytes!("../../../../data/enemy_extras/3.tsv.zs"),
    include_bytes!("../../../../data/enemy_extras/4.tsv.zs"),
    include_bytes!("../../../../data/enemy_extras/5.tsv.zs"),
    include_bytes!("../../../../data/enemy_extras/6.tsv.zs"),
    include_bytes!("../../../../data/enemy_extras/7.tsv.zs"),
    include_bytes!("../../../../data/enemy_extras/8.tsv.zs"),
    include_bytes!("../../../../data/enemy_extras/9.tsv.zs"),
];
pub const KINDS_FILE: &str = "data/enemy_kinds.json";
pub const PLACEMENTS_FILE: &str = "data/enemy_placements.json";
pub const GATES_FILE: &str = "data/gates.json";
pub const GATES_SPEC: &str = "docs/features/gates/spec.md";
pub const OLD_GATE_FIELDS: [&str; 7] = ["is_gate", "not_a_gate_reason", "guards_can_be_swapped", "guards_cannot_be_swapped_reason", "barrier", "target", "requires"];
const SOULS_ROLES: [&str; 2] = ["entry", "exit"];
const SILVER_HOLDS: [&str; 3] = ["game", "counter", "lock"];
const BARRIER_STYLE: &str = "enemy_barrier_";
const COUNTER_KIND: &str = "Obj_EnemyCounter_A_";
pub const RANK_MIN: u8 = 1;
pub const RANK_MAX: u8 = 10;
const SPAWNED_SOULS: [(&str, &str); 1] = [("BigOcto", "Shabom")];
const VOID_REACH: f64 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    Floor,
    Ceiling,
    Wall,
    Air,
    WaterSurface,
    Underwater,
    Sand,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Movement {
    Walks,
    Hops,
    Flies,
    Swims,
    Hangs,
    Burrows,
    Fixed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Vanilla,
    Special,
    Hand,
    Generated,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Vanilla,
    Custom,
    Extra,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KindType {
    Ordinary,
    Miniboss,
    Boss,
    Mimic,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Age {
    Child,
    Adult,
    Both,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Enemy,
    Boss,
    Scrub,
    GoldSkulltula,
    DreamWorld,
}

pub const ANCHORS: &[(&str, Anchor)] = &[
    ("floor", Anchor::Floor),
    ("ceiling", Anchor::Ceiling),
    ("wall", Anchor::Wall),
    ("air", Anchor::Air),
    ("water_surface", Anchor::WaterSurface),
    ("underwater", Anchor::Underwater),
    ("sand", Anchor::Sand),
];
pub const MOVES: &[(&str, Movement)] = &[
    ("walks", Movement::Walks),
    ("hops", Movement::Hops),
    ("flies", Movement::Flies),
    ("swims", Movement::Swims),
    ("hangs", Movement::Hangs),
    ("burrows", Movement::Burrows),
    ("fixed", Movement::Fixed),
];
pub const KIND_SOURCES: &[(&str, Source)] = &[("vanilla", Source::Vanilla), ("custom", Source::Custom)];
pub const KIND_TYPES: &[(&str, KindType)] = &[
    ("ordinary", KindType::Ordinary),
    ("miniboss", KindType::Miniboss),
    ("boss", KindType::Boss),
    ("mimic", KindType::Mimic),
    ("other", KindType::Other),
];
pub const PLACE_ORIGINS: &[(&str, Origin)] = &[("vanilla", Origin::Vanilla), ("special", Origin::Special), ("hand", Origin::Hand), ("generated", Origin::Generated)];
pub const PLACE_SOURCES: &[(&str, Source)] =&[("vanilla", Source::Vanilla), ("extra", Source::Extra)];
pub const AGES: &[(&str, Age)] = &[("child", Age::Child), ("adult", Age::Adult), ("both", Age::Both)];
pub const SCOPES: &[(&str, Scope)] = &[
    ("enemy", Scope::Enemy),
    ("boss", Scope::Boss),
    ("scrub", Scope::Scrub),
    ("gold_skulltula", Scope::GoldSkulltula),
    ("dream_world", Scope::DreamWorld),
];
pub const OTHER_SOUL: &str = "other";
pub const SOULS: &[(&str, &str, &str)] = &[
    ("anubis", "Anubis", "Anubis"),
    ("armos", "Armos", "Armos"),
    ("beamos", "Beamos", "Beamos, Long-Range Beamos"),
    ("biri", "Biris and Baris", "Bari, Biri"),
    ("bubble", "Bubbles", "Blue Bubble, Green Bubble, Big Green Bubble, White Bubble"),
    ("dark_link", "Dark Link", "Dark Link"),
    ("dead_hand", "Dead Hands", "Dead Hand"),
    ("deku_baba", "Deku Babas", "Deku Baba, Withered Deku Baba"),
    ("dinolfos", "Dinolfos", "Dinolfos"),
    ("dodongo", "Dodongos", "Baby Dodongo, Dodongo"),
    ("flare_dancer", "Flare Dancers", "Flare Dancer"),
    ("floormaster", "Floormasters", "Floormaster, Invisible Floormaster, Mini Floormaster"),
    ("freezard", "Freezards", "Freezard, Stationary Freezard"),
    ("gerudo", "Gerudo Fighters", "Gerudo Fighter"),
    ("gohma_larvae", "Gohma Larvae", "Gohma Egg, Gohma Larva"),
    ("guay", "Guays", "Guay, Flock Guay, Boss Guay"),
    ("iron_knuckle", "Iron Knuckles", "Black Iron Knuckle, Silver Iron Knuckle, White Iron Knuckle"),
    ("keese", "Keese", "Keese, Fire Keese, Ice Keese, Invisible Keese"),
    ("leever", "Leevers", "Leever, Big Leever"),
    ("like_like", "Like Likes", "Like Like"),
    ("lizalfos", "Lizalfos", "Lizalfos, Miniboss Lizalfos"),
    ("scrub", "Mad Scrubs", "Mad Scrub"),
    ("moblin", "Moblins", "Club Moblin, Spear Moblin"),
    ("octorok", "Octoroks", "Octorok, Big Octo"),
    ("peahat", "Peahats", "Peahat, Flying Peahat, Peahat Larva"),
    ("poe", "Poes", "Poe, Blue Poe, Fire Poe, Green Poe, Red Poe, Meg, Sharp, Flat"),
    ("redead", "ReDeads and Gibdos", "ReDead, Gibdo"),
    ("shabom", "Shaboms", "Shabom"),
    ("shell_blade", "Shell Blades", "Shell Blade"),
    ("skull_kid", "Skull Kids", "Skull Kid"),
    ("skulltula", "Skulltulas", "Skulltula, Invisible Skulltula, Skullwalltula"),
    ("spike", "Spikes", "Spike"),
    ("stalchild", "Stalchildren", "Stalchild, Big Stalchild"),
    ("stalfos", "Stalfos", "Stalfos, Child Stalfos, Weak Stalfos"),
    ("stinger", "Stingers", "Stinger, Underwater Stinger"),
    ("tailpasaran", "Tailpasarans", "Tailpasaran"),
    ("tektite", "Tektites", "Blue Tektite, Red Tektite"),
    ("torch_slug", "Torch Slugs", "Torch Slug"),
    ("wallmaster", "Wallmasters", "Wallmaster"),
    ("wolfos", "Wolfos", "Wolfos, White Wolfos"),
    (OTHER_SOUL, "Other", "Any enemy not listed above."),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Death {
    Once,
    RespawnsOnLoad,
    AlwaysRespawns,
    Splits,
    Revives,
    Never,
}

pub const DEATHS: &[(&str, Death)] = &[
    ("once", Death::Once),
    ("respawns_on_load", Death::RespawnsOnLoad),
    ("always_respawns", Death::AlwaysRespawns),
    ("splits", Death::Splits),
    ("revives", Death::Revives),
    ("never", Death::Never),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Space {
    pub clear_radius: Option<f64>,
    pub headroom: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    pub radius: f64,
    pub height: f64,
    pub rise: f64,
}

pub const SLACK: f64 = 1e-6;
const ROUNDED: f64 = 0.01;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sizes {
    pub min: f64,
    pub max: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dies {
    pub sword: Option<bool>,
    pub bomb: Option<bool>,
    pub boomerang: Option<bool>,
    pub stick: Option<bool>,
    pub slingshot: Option<bool>,
    pub hammer: Option<bool>,
    pub dins_fire: Option<bool>,
    pub hookshot: Option<bool>,
    pub shield: Option<bool>,
    pub bow: Option<bool>,
    pub fire_arrows: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Kind {
    pub id: String,
    pub name: String,
    pub rank: Option<u8>,
    pub source: Source,
    pub kind_type: KindType,
    pub base: Option<String>,
    pub family: String,
    pub soul: Option<String>,
    pub soul_exempt: bool,
    pub soul_exempt_reason: Option<String>,
    pub can_kill: Option<String>,
    pub dies_by: Dies,
    pub dies_by_combo: Vec<[&'static str; 2]>,
    pub movement: Option<Movement>,
    pub anchors: Vec<Anchor>,
    pub body: Option<Body>,
    pub scale: Option<Sizes>,
    pub needs: Option<Space>,
    pub enters_voids: Option<bool>,
    pub enters_voids_note: Option<String>,
    pub enters_water: Option<bool>,
    pub enters_water_note: Option<String>,
    pub spawns_alone: Option<bool>,
    pub companions: Vec<String>,
    pub joint_count: u32,
    pub drops: Option<String>,
    pub outputs: Option<Vec<String>>,
    pub can_be_randomly_placed: bool,
    pub can_be_hand_placed: bool,
    pub cannot_be_placed_reason: Option<String>,
    pub can_guard: bool,
    pub cannot_guard_reason: Option<String>,
    pub can_be_invisible: bool,
    pub cannot_be_invisible_reason: Option<String>,
    pub links_not_needed: Option<String>,
    pub ground_lift: Option<f64>,
    pub holds_item: Option<bool>,
    pub dies: Option<Death>,
    pub perches: bool,
}

fn in_groups(raw: &str) -> bool {
    SOULS.iter().any(|(k, _, _)| *k != OTHER_SOUL && k.eq_ignore_ascii_case(raw))
}

impl Kind {
    pub fn filter_key(&self) -> &str {
        [self.soul.as_deref(), Some(self.family.as_str())].into_iter().flatten().find(|r| in_groups(r)).unwrap_or(OTHER_SOUL)
    }

    pub fn is_miniboss(&self) -> bool {
        self.kind_type == KindType::Miniboss
    }

    pub fn spawned_soul(&self) -> Option<&'static str> {
        SPAWNED_SOULS.iter().find(|x| x.0 == self.family).map(|x| x.1)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Offer {
    pub anchor: Anchor,
    pub space: Space,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Open {
    pub pos: [f64; 3],
    pub anchor: Anchor,
    pub distance: f64,
    pub space: Space,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub offers: Vec<Offer>,
    pub floor_drop: Option<f64>,
    pub water_depth: Option<f64>,
    pub nearest_open: Option<Open>,
    pub has_voids: Option<bool>,
    pub offers_from: String,
    pub water_near: Option<bool>,
    pub measured: Option<Measured>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Measured {
    pub kind: String,
    pub inside: bool,
    pub row: &'static Row,
}

pub const REGION: f64 = 3.0;
pub const AIR_DROP: f64 = 0.6;
pub const OFFERS_FROM: &[&str] = &["region", "region, water from the kind", "point"];

#[derive(Clone, Debug, PartialEq)]
pub struct AltSpot {
    pub pos: [f64; 3],
    pub rot_y: Option<f64>,
    pub spot: Spot,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ResolvedSpot<'a> {
    Primary(&'a Spot),
    Alt(&'a AltSpot),
}

impl<'a> ResolvedSpot<'a> {
    pub fn spot(self) -> &'a Spot {
        match self {
            ResolvedSpot::Primary(s) => s,
            ResolvedSpot::Alt(a) => &a.spot,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Placement {
    pub id: String,
    pub hash: Option<u64>,
    pub source: Source,
    pub origin: Origin,
    pub gate: Option<String>,
    pub setting: Option<String>,
    pub shuffle: bool,
    pub map: String,
    pub room: Option<i64>,
    pub age: Age,
    pub kind: String,
    pub scale: Option<f64>,
    pub scope: Scope,
    pub pos: [f64; 3],
    pub rot_y: f64,
    pub spot: Option<Spot>,
    pub alt_spot: Option<AltSpot>,
    pub drop: Option<String>,
    pub can_be_swapped: bool,
    pub cannot_be_swapped_reason: Option<String>,
    pub always: bool,
    pub behavior: Option<String>,
    pub generated: Option<String>,
    pub region: Option<String>,
    pub item_spot: Option<[f64; 3]>,
    pub requires: Option<String>,
    pub soul_exempt: bool,
    pub soul_exempt_reason: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Opens {
    pub locations: Vec<String>,
    pub exits: Vec<String>,
    pub entries: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Watch {
    pub placement: String,
    pub reads: Vec<String>,
    pub counted: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub center: [f64; 3],
    pub half: [f64; 2],
    pub height: f64,
    pub yaw: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Barrier {
    pub name: String,
    pub map: String,
    pub walls: Vec<([f64; 3], [f64; 3])>,
    pub sink: f64,
    pub radius: f64,
    pub guard_kind: Option<String>,
    pub more_kind: Option<String>,
    pub loose: Vec<[f64; 3]>,
    pub scale: f64,
    pub closed_forest_only: bool,
    pub held: bool,
    pub zone: Option<Zone>,
    pub spot: Option<[f32; 3]>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CamView {
    pub pos: [f64; 3],
    pub yaw: f64,
    pub pitch: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GateCameras {
    pub trigger: Option<CamView>,
    pub unlock: Option<CamView>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlaytestSpot {
    pub pos: [f64; 3],
    pub yaw: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Gate {
    pub id: String,
    pub barrier: Option<Barrier>,
    pub source: Source,
    pub setting: Option<String>,
    pub map: String,
    pub room: Option<i64>,
    pub module: Option<String>,
    pub timed: bool,
    pub opens: Option<Opens>,
    pub watches: Vec<Watch>,
    pub shadowed_watches: Vec<Watch>,
    pub can_be_swapped: bool,
    pub cannot_be_swapped_reason: Option<String>,
    pub beyond_dungeon_door: bool,
    pub cameras: GateCameras,
    pub playtest: Option<PlaytestSpot>,
    pub special: Option<String>,
    pub target: Option<Target>,
    pub locks: Vec<String>,
    pub can_have: Vec<Lock>,
    pub held: bool,
    pub souls: Vec<Souls>,
    pub silver: Option<Silver>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Silver {
    pub order: u8,
    pub tag: String,
    pub item: String,
    pub text: String,
    pub files: Vec<String>,
    pub spots: Vec<(String, Vec<u64>)>,
    pub solved: Vec<String>,
    pub spare: Vec<String>,
    pub logic: String,
    pub cut: Vec<String>,
    pub request: bool,
    pub hold: SilverHold,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SilverHold {
    Game,
    Counter(String),
    Lock { logic: String, input: String, also: Vec<String> },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Souls {
    Entry { module: String, instance: Option<String> },
    Exit { scene: String, hash: u64, counter: Option<String> },
}

impl Gate {
    pub fn by_enemies(&self) -> bool {
        self.source == Source::Extra || self.locks.iter().any(|l| l == gl::ENEMIES)
    }

    pub fn qualifies(&self) -> bool {
        self.by_enemies() && self.can_be_swapped && self.opens.is_some()
    }

    pub fn all_watches(&self) -> impl Iterator<Item = &Watch> {
        self.watches.iter().chain(self.shadowed_watches.iter())
    }
}

#[derive(Clone, Debug, Default)]
pub struct Data {
    pub kinds: Tree<String, Kind>,
    pub placements: Vec<Placement>,
    pub gates: Tree<String, Gate>,
    ids: Map<String, usize>,
    keeps: Map<u64, usize>,
    hashes: Map<u64, Vec<usize>>,
    voids: Set<(String, Option<i64>)>,
    void_pts: Vec<(String, [f64; 3])>,
}

fn bad(w: &str, f: &str, what: &str) -> E {
    E::Msg(format!("enemy data: {w}: field {f} {what}"))
}

fn field<'a>(j: &'a J, w: &str, f: &str) -> Res<&'a J> {
    j.get(f).ok_or_else(|| bad(w, f, "is missing"))
}

fn maybe<T>(j: &J, w: &str, f: &str, p: impl Fn(&J) -> Option<T>, want: &str) -> Res<Option<T>> {
    let v: &J = field(j, w, f)?;
    if matches!(v, J::Null) {
        return Ok(None);
    }
    p(v).map(Some).ok_or_else(|| bad(w, f, &format!("is not {want}")))
}

fn must<T>(j: &J, w: &str, f: &str, p: impl Fn(&J) -> Option<T>, want: &str) -> Res<T> {
    maybe(j, w, f, p, want)?.ok_or_else(|| bad(w, f, &format!("is null, wanted {want}")))
}

fn text(v: &J) -> Option<String> {
    v.as_str().map(|s| s.to_string())
}

fn num(v: &J) -> Option<f64> {
    v.as_f64()
}

fn or_null<T>(v: &J, p: impl Fn(&J) -> Option<T>) -> Option<Option<T>> {
    if matches!(v, J::Null) { Some(None) } else { p(v).map(Some) }
}

fn texts(v: &J) -> Option<Vec<String>> {
    v.as_arr()?.iter().map(text).collect()
}

fn word<T: Copy>(t: &'static [(&'static str, T)]) -> impl Fn(&J) -> Option<T> {
    move |v: &J| -> Option<T> {
        let s: &str = v.as_str()?;
        t.iter().find(|(n, _)| *n == s).map(|(_, x)| *x)
    }
}

fn vec3(v: &J) -> Option<[f64; 3]> {
    match v.as_arr()? {
        [x, y, z] => Some([x.as_f64()?, y.as_f64()?, z.as_f64()?]),
        _ => None,
    }
}

fn space(v: &J) -> Option<Space> {
    Some(Space { clear_radius: or_null(v.get("clear_radius")?, num)?, headroom: or_null(v.get("headroom")?, num)? })
}

fn offer(v: &J) -> Option<Offer> {
    Some(Offer { anchor: word(ANCHORS)(v.get("anchor")?)?, space: space(v)? })
}

fn open(v: &J) -> Option<Open> {
    Some(Open { pos: vec3(v.get("pos")?)?, anchor: word(ANCHORS)(v.get("anchor")?)?, distance: v.get("distance")?.as_f64()?, space: space(v)? })
}

fn spot(v: &J) -> Option<Spot> {
    let offers: Vec<Offer> = v.get("offers")?.as_arr()?.iter().map(offer).collect::<Option<Vec<Offer>>>()?;
    let from: String = text(v.get("offers_from")?).filter(|s| OFFERS_FROM.contains(&s.as_str()))?;
    Some(Spot { offers, floor_drop: or_null(v.get("floor_drop")?, num)?, water_depth: or_null(v.get("water_depth")?, num)?, nearest_open: or_null(v.get("nearest_open")?, open)?, has_voids: or_null(v.get("has_voids")?, J::as_bool)?, offers_from: from, water_near: or_null(v.get("water_near")?, J::as_bool)?, measured: None })
}

fn alt_spot(v: &J) -> Option<AltSpot> {
    let pos: [f64; 3] = vec3(v.get("pos")?)?;
    let rot_y: Option<f64> = match v.get("rot_y") {
        None => None,
        Some(r) => or_null(r, num)?,
    };
    let s: Spot = spot(v.get("spot")?)?;
    Some(AltSpot { pos, rot_y, spot: s })
}

fn watch(v: &J) -> Option<Watch> {
    Some(Watch { placement: text(v.get("placement")?)?, reads: texts(v.get("reads")?)?, counted: v.get("counted")?.as_bool()? })
}

fn reason(j: &J, w: &str, can: &str, why: &str, ok: bool) -> Res<Option<String>> {
    let given: Option<String> = match j.get(why) {
        None => None,
        Some(v) => or_null(v, text).ok_or_else(|| bad(w, why, "is not text"))?,
    };
    let given: Option<String> = given.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    if !ok && given.is_none() {
        return Err(bad(w, why, &format!("is missing, and {can} is false")));
    }
    Ok(given)
}

fn exempt(j: &J, w: &str) -> Res<(bool, Option<String>)> {
    let on: bool = if j.get("soul_exempt").is_some() { must(j, w, "soul_exempt", J::as_bool, "true or false")? } else { false };
    let why: Option<String> = match j.get("soul_exempt_reason") {
        None => None,
        Some(v) => or_null(v, text).ok_or_else(|| bad(w, "soul_exempt_reason", "is not text"))?,
    };
    let why: Option<String> = why.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    if on && why.is_none() {
        return Err(bad(w, "soul_exempt_reason", "is missing, and soul_exempt is true"));
    }
    Ok((on, why))
}

fn entries<'a>(j: &'a J, file: &str) -> Res<&'a [(String, J)]> {
    j.as_obj().ok_or_else(|| E::Msg(format!("enemy data: {file}: the top level is not an object")))
}

fn parsed(t: &str, file: &str) -> Res<J> {
    js::parse(t).map_err(|e| E::Msg(format!("enemy data: {file}: {e}")))
}

fn dies(j: &J, w: &str) -> Res<Dies> {
    let f = |n: &str| maybe(j, w, n, J::as_bool, "true, false or null");
    Ok(Dies {
        sword: f("dies_by_sword")?,
        bomb: f("dies_by_bomb")?,
        boomerang: f("dies_by_boomerang")?,
        stick: f("dies_by_stick")?,
        slingshot: f("dies_by_slingshot")?,
        hammer: f("dies_by_hammer")?,
        dins_fire: f("dies_by_dins_fire")?,
        hookshot: f("dies_by_hookshot")?,
        shield: f("dies_by_shield")?,
        bow: f("dies_by_bow")?,
        fire_arrows: f("dies_by_fire_arrows")?,
    })
}

fn weapon(v: &J) -> Option<&'static str> {
    let s: &str = v.as_str()?;
    crate::enemy_rando::kill_gen::WEAPONS.iter().find(|w| w.0 == s).map(|w| w.0)
}

fn combos(v: &J) -> Option<Vec<[&'static str; 2]>> {
    v.as_arr()?
        .iter()
        .map(|p| {
            let n: Vec<&'static str> = p.as_arr()?.iter().map(weapon).collect::<Option<Vec<&'static str>>>()?;
            (n.len() == 2 && n[0] != n[1]).then(|| [n[0], n[1]])
        })
        .collect()
}

fn kind(id: &str, j: &J) -> Res<Kind> {
    let w: String = format!("{KINDS_FILE} {id}");
    let w: &str = &w;
    let random: bool = must(j, w, "can_be_randomly_placed", J::as_bool, "true or false")?;
    let hand: bool = must(j, w, "can_be_hand_placed", J::as_bool, "true or false")?;
    if random && !hand {
        return Err(bad(w, "can_be_randomly_placed", "is true, and can_be_hand_placed is false"));
    }
    let why: Option<String> = reason(j, w, "can_be_hand_placed", "cannot_be_placed_reason", hand)?;
    let can_guard: bool = if j.get("can_guard").is_some() { must(j, w, "can_guard", J::as_bool, "true or false")? } else { true };
    let guard_why: Option<String> = reason(j, w, "can_guard", "cannot_guard_reason", can_guard)?;
    let invis: bool = if j.get("can_be_invisible").is_some() { must(j, w, "can_be_invisible", J::as_bool, "true or false")? } else { false };
    let invis_why: Option<String> = if j.get("can_be_invisible").is_some() {
        reason(j, w, "can_be_invisible", "cannot_be_invisible_reason", invis)?
    } else {
        None
    };
    let voids: Option<bool> = maybe(j, w, "enters_voids", J::as_bool, "true, false or null")?;
    let seen: Option<String> = reason(j, w, "enters_voids", "enters_voids_note", true)?;
    if voids.is_some() && seen.is_none() {
        return Err(bad(w, "enters_voids_note", "is missing, and enters_voids is not null"));
    }
    let water: Option<bool> = if j.get("enters_water").is_some() { maybe(j, w, "enters_water", J::as_bool, "true, false or null")? } else { None };
    let wet: Option<String> = reason(j, w, "enters_water", "enters_water_note", true)?;
    if water.is_some() && wet.is_none() {
        return Err(bad(w, "enters_water_note", "is missing, and enters_water is not null"));
    }
    let (ex, ex_why): (bool, Option<String>) = exempt(j, w)?;
    let k: Kind = Kind {
        soul_exempt: ex,
        soul_exempt_reason: ex_why,
        id: id.to_string(),
        name: must(j, w, "name", text, "text")?,
        rank: rank(j, w)?,
        source: must(j, w, "source", word(KIND_SOURCES), "vanilla or custom")?,
        kind_type: must(j, w, "type", word(KIND_TYPES), "ordinary, miniboss, boss, mimic or other")?,
        base: maybe(j, w, "base", text, "text")?,
        family: must(j, w, "family", text, "text")?,
        soul: maybe(j, w, "soul", |v: &J| text(v).filter(|s| in_groups(s) || crate::enemy_souls::souls::of_suffix(s).is_some_and(|b| crate::enemy_souls::souls::SOULS.contains(b))), "a known enemy soul or null")?,
        can_kill: maybe(j, w, "can_kill", text, "text")?,
        dies_by: dies(j, w)?,
        dies_by_combo: if j.get("dies_by_combo").is_some() { must(j, w, "dies_by_combo", combos, "a list of pairs of two different weapon names")? } else { Vec::new() },
        movement: maybe(j, w, "movement", word(MOVES), "a movement")?,
        anchors: must(j, w, "anchors", |v: &J| v.as_arr()?.iter().map(word(ANCHORS)).collect(), "a list of anchors")?,
        body: maybe(j, w, "body", |v: &J| Some(Body { radius: v.get("radius")?.as_f64()?, height: v.get("height")?.as_f64()?, rise: v.get("rise").map_or(Some(0.0), J::as_f64)? }), "an object with radius, height and an optional rise")?,
        scale: maybe(j, w, "scale", |v: &J| Some(Sizes { min: v.get("min")?.as_f64()?, max: v.get("max")?.as_f64()? }), "an object with min and max")?,
        needs: maybe(j, w, "needs", space, "an object with clear_radius and headroom")?,
        enters_voids: voids,
        enters_voids_note: seen,
        enters_water: water,
        enters_water_note: wet,
        spawns_alone: maybe(j, w, "spawns_alone", J::as_bool, "true or false")?,
        companions: must(j, w, "companions", texts, "a list of text")?,
        joint_count: must(j, w, "joint_count", |v: &J| v.as_i64().and_then(|n| u32::try_from(n).ok()), "a whole number from 0")?,
        drops: maybe(j, w, "drops", text, "text")?,
        outputs: maybe(j, w, "outputs", texts, "a list of text")?,
        can_be_randomly_placed: random,
        can_be_hand_placed: hand,
        cannot_be_placed_reason: why,
        can_guard,
        cannot_guard_reason: guard_why,
        can_be_invisible: invis,
        cannot_be_invisible_reason: invis_why,
        links_not_needed: if j.get("links_not_needed").is_some() { Some(must(j, w, "links_not_needed", |v: &J| text(v).filter(|s| !s.is_empty()), "text saying why")?) } else { None },
        ground_lift: if j.get("ground_lift").is_some() { Some(must(j, w, "ground_lift", |v: &J| v.as_f64().filter(|n| *n > 0.0), "a number above 0")?) } else { None },
        holds_item: if j.get("holds_item").is_some() { maybe(j, w, "holds_item", J::as_bool, "true, false or null")? } else { None },
        dies: if j.get("dies").is_some() { maybe(j, w, "dies", word(DEATHS), "once, respawns_on_load, always_respawns, splits, revives or never")? } else { None },
        perches: false,
    };
    above_body(&k, w)?;
    Ok(k)
}

fn above_body(k: &Kind, w: &str) -> Res<()> {
    let (Some(b), Some(n)) = (k.body.as_ref(), k.needs.as_ref()) else {
        return Ok(());
    };
    if n.clear_radius.is_some_and(|c| c + SLACK < b.radius) {
        return Err(bad(w, "needs", &format!("has a clear_radius below the body's radius {}", b.radius)));
    }
    let tall: f64 = b.height + b.rise.max(k.ground_lift.unwrap_or(0.0));
    if n.headroom.is_some_and(|h| h + SLACK < tall) {
        return Err(bad(w, "needs", &format!("has a headroom below the body's height over its rise or ground lift {tall:.3}")));
    }
    Ok(())
}

fn placement(i: usize, j: &J) -> Res<Placement> {
    let id: String = must(j, &format!("{PLACEMENTS_FILE} entry {i}"), "id", text, "text")?;
    let w: String = format!("{PLACEMENTS_FILE} {id}");
    let w: &str = &w;
    let can: bool = must(j, w, "can_be_swapped", J::as_bool, "true or false")?;
    let why: Option<String> = reason(j, w, "can_be_swapped", "cannot_be_swapped_reason", can)?;
    let (ex, ex_why): (bool, Option<String>) = exempt(j, w)?;
    Ok(Placement {
        soul_exempt: ex,
        soul_exempt_reason: ex_why,
        hash: maybe(j, w, "hash", |v: &J| u64::from_str_radix(v.as_str()?, 16).ok(), "a hex hash")?,
        source: must(j, w, "source", word(PLACE_SOURCES), "vanilla or extra")?,
        origin: must(j, w, "origin", word(PLACE_ORIGINS), "vanilla, special, hand or generated")?,
        gate: if j.get("gate").is_some() { maybe(j, w, "gate", text, "text")? } else { None },
        setting: maybe(j, w, "setting", text, "text")?,
        shuffle: must(j, w, "shuffle", J::as_bool, "true or false")?,
        map: must(j, w, "map", text, "text")?,
        room: maybe(j, w, "room", J::as_i64, "a whole number")?,
        age: must(j, w, "age", word(AGES), "child, adult or both")?,
        kind: must(j, w, "kind", text, "text")?,
        scale: maybe(j, w, "scale", num, "a number")?,
        scope: must(j, w, "scope", word(SCOPES), "a scope")?,
        pos: must(j, w, "pos", vec3, "three numbers")?,
        rot_y: must(j, w, "rot_y", num, "a number")?,
        spot: maybe(j, w, "spot", spot, "a spot (offers, floor_drop, water_depth, nearest_open)")?,
        alt_spot: if j.get("alt_spot").is_some() { maybe(j, w, "alt_spot", alt_spot, "an alternate spot (pos, optional rot_y, spot)")? } else { None },
        drop: must(j, w, "drop", |v: &J| or_null(v.get("location")?, text), "an object with location")?,
        can_be_swapped: can,
        cannot_be_swapped_reason: why,
        always: if j.get("always").is_some() { must(j, w, "always", J::as_bool, "true or false")? } else { false },
        behavior: if j.get("behavior").is_some() { maybe(j, w, "behavior", text, "text")? } else { None },
        generated: if j.get("generated").is_some() { maybe(j, w, "generated", text, "text")? } else { None },
        region: if j.get("region").is_some() { maybe(j, w, "region", |v: &J| text(v).filter(|s| !s.is_empty()), "text")? } else { None },
        item_spot: if j.get("item_spot").is_some() { maybe(j, w, "item_spot", |v: &J| vec3(v.get("pos")?), "an object with pos (three numbers)")? } else { None },
        requires: if j.get("requires").is_some() { maybe(j, w, "requires", |v: &J| text(v).filter(|s| !s.is_empty()), "text")? } else { None },
        id,
    })
}

fn wall(v: &J) -> Option<([f64; 3], [f64; 3])> {
    match v.as_arr()? {
        [a, b] => Some((vec3(a)?, vec3(b)?)),
        _ => None,
    }
}

fn zone(v: &J) -> Option<Zone> {
    let half: [f64; 2] = match v.get("half")?.as_arr()? {
        [x, z] => [x.as_f64()?, z.as_f64()?],
        _ => return None,
    };
    Some(Zone { center: vec3(v.get("center")?)?, half, height: num(v.get("height")?)?, yaw: num(v.get("yaw")?)? })
}

fn barrier(j: &J, w: &str, l: &Lock, held: bool) -> Res<Barrier> {
    must(j, w, "style", |v: &J| text(v).filter(|s| gl::STYLES.contains(&s.as_str())), "one of the game's enemy barriers")?;
    Ok(Barrier {
        name: must(j, w, "name", text, "text")?,
        map: must(j, w, "map", text, "text")?,
        walls: must(j, w, "walls", |v: &J| v.as_arr()?.iter().map(wall).collect(), "a list of [a, b] wall ends")?,
        sink: must(j, w, "sink", num, "a number")?,
        radius: must(j, w, "radius", num, "a number")?,
        guard_kind: l.guard_kind.clone(),
        more_kind: l.more_kind.clone(),
        loose: must(j, w, "loose", |v: &J| v.as_arr()?.iter().map(vec3).collect(), "a list of points")?,
        scale: must(j, w, "scale", num, "a number")?,
        closed_forest_only: must(j, w, "closed_forest_only", J::as_bool, "true or false")?,
        held,
        zone: l.zone.clone(),
        spot: if j.get("spot").is_some() { maybe(j, w, "spot", |v: &J| vec3(v).map(|p: [f64; 3]| [p[0] as f32, p[1] as f32, p[2] as f32]), "three numbers")? } else { None },
    })
}

fn chest(j: &J, w: &str) -> Res<Target> {
    let chest: u64 = must(j, w, "hash", |v: &J| text(v).filter(|s| s.len() == 16).and_then(|s| u64::from_str_radix(&s, 16).ok()), "16 hex digits")?;
    Ok(Target::Chest { name: must(j, w, "name", text, "text")?, map: must(j, w, "map", text, "text")?, chest })
}

fn can_have(j: &J, w: &str, extra: bool) -> Res<Vec<Lock>> {
    let all: &[(String, J)] = j.as_obj().ok_or_else(|| bad(w, "can_have", "is not an object"))?;
    if extra && all.is_empty() {
        return Err(gl::refused(w, Gw::NoLock));
    }
    let mut out: Vec<Lock> = Vec::new();
    for (k, v) in all {
        let at: String = format!("{w} can_have {k}");
        match gl::KINDS.iter().find(|(n, _)| n == k).map(|(_, x)| *x) {
            Some(kind) => out.push(Lock {
                kind,
                guard_kind: maybe(v, &at, "guard_kind", text, "text")?,
                more_kind: maybe(v, &at, "more_kind", text, "text")?,
                zone: maybe(v, &at, "zone", zone, "an object with center, half, height and yaw")?,
            }),
            None if !extra && k == gl::SILVER_RUPEES => {
                must(v, &at, "tag", text, "text")?;
            }
            None => return Err(gl::refused(w, Gw::UnknownLock)),
        }
    }
    Ok(out)
}

fn lock_type(v: &J, w: &str) -> Res<String> {
    let t: String = must(v, w, "type", text, "text")?;
    if !gl::LOCKS.contains(&t.as_str()) {
        return Err(gl::refused(w, Gw::UnknownLock));
    }
    Ok(t)
}

fn hex(v: &J) -> Option<u64> {
    text(v).filter(|s| s.len() == 16).and_then(|s| u64::from_str_radix(&s, 16).ok())
}

fn souls(id: &str, module: Option<&str>, ts: &[J], w: &str) -> Res<Vec<Souls>> {
    let mut out: Vec<Souls> = Vec::new();
    for t in ts.iter().filter(|t| t.get("souls").is_some()) {
        let role: String = must(t, w, "souls", |v: &J| text(v).filter(|s| SOULS_ROLES.contains(&s.as_str())), "entry or exit")?;
        if role == SOULS_ROLES[0] {
            let module: String = match (t.get("logic"), module) {
                (Some(_), _) => must(t, w, "logic", text, "text")?,
                (None, Some(m)) => m.to_string(),
                (None, None) => return Err(bad(w, "logic", "is missing and the gate has no module")),
            };
            let instance: Option<String> = if t.get("instance").is_some() { maybe(t, w, "instance", text, "text")? } else { None };
            out.push(Souls::Entry { module, instance });
            continue;
        }
        let hash: u64 = must(t, w, "hash", hex, "16 hex digits")?;
        let scene: String = if t.get("map").is_some() { must(t, w, "map", text, "text")? } else { id.split('/').next().unwrap_or(id).to_string() };
        let counter: Option<String> = if t.get("style").is_some() { Some(must(t, w, "style", |v: &J| v.as_str()?.strip_prefix(BARRIER_STYLE).map(|n: &str| format!("{COUNTER_KIND}{n}")), "one of the game's enemy barriers")?) } else { None };
        out.push(Souls::Exit { scene, hash, counter });
    }
    Ok(out)
}

fn logic_path(module: &str) -> String {
    format!("Logic/{module}.logic.module.ainb")
}

fn silver_spot(v: &J) -> Option<(String, Vec<u64>)> {
    Some((text(v.get("name")?)?, v.get("hashes")?.as_arr()?.iter().map(hex).collect::<Option<Vec<u64>>>()?))
}

fn silver_hold(h: &J, module: &str, w: &str) -> Res<SilverHold> {
    let kind: String = must(h, w, "hold", |v: &J| text(v).filter(|s| SILVER_HOLDS.contains(&s.as_str())), "game, counter or lock")?;
    if kind == SILVER_HOLDS[1] {
        return Ok(SilverHold::Counter(must(h, w, "flag", text, "text")?));
    }
    if kind == SILVER_HOLDS[2] {
        let m: String = if h.get("logic").is_some() { must(h, w, "logic", text, "text")? } else { module.to_string() };
        let also: Vec<String> = if h.get("also").is_some() { must(h, w, "also", texts, "a list of flags")? } else { Vec::new() };
        return Ok(SilverHold::Lock { logic: logic_path(&m), input: must(h, w, "input", text, "text")?, also });
    }
    Ok(SilverHold::Game)
}

fn silver(can: &J, module: Option<&str>, ts: &[J], w: &str) -> Res<Option<Silver>> {
    let Some(v) = can.get(gl::SILVER_RUPEES) else {
        return Ok(None);
    };
    let at: String = format!("{w} can_have {}", gl::SILVER_RUPEES);
    let module: &str = module.ok_or_else(|| bad(w, "module", "is missing on a gate in the silver rupee shuffle"))?;
    let held: Vec<&J> = ts.iter().filter_map(|t| t.get(gl::SILVER_RUPEES)).collect();
    let [h] = held[..] else {
        return Err(bad(w, "targets", "should name one silver_rupees target"));
    };
    Ok(Some(Silver {
        order: must(v, &at, "order", |x: &J| x.as_i64().and_then(|n| u8::try_from(n).ok()).filter(|n| *n > 0), "a whole number from 1")?,
        tag: must(v, &at, "tag", text, "text")?,
        item: must(v, &at, "item", text, "text")?,
        text: must(v, &at, "text", text, "text")?,
        files: must(v, &at, "files", texts, "a list of files")?,
        spots: must(v, &at, "spots", |x: &J| x.as_arr()?.iter().map(silver_spot).collect(), "a list of spots with name and hashes")?,
        solved: must(v, &at, "solved", texts, "a list of flags")?,
        spare: must(v, &at, "spare", texts, "a list of flags")?,
        logic: logic_path(module),
        cut: must(v, &at, "cut", texts, "a list of flags")?,
        request: must(v, &at, "request", J::as_bool, "true or false")?,
        hold: silver_hold(h, module, &format!("{w} targets {}", gl::SILVER_RUPEES))?,
    }))
}

fn target_kind(v: &J, w: &str) -> Res<String> {
    must(v, w, "kind", |x: &J| text(x).filter(|s| gl::TARGETS.contains(&s.as_str())), "door, chest, wall, ice, net or other")
}

fn fold(gates: &mut Tree<String, Gate>) {
    let parts: Vec<String> = gates.keys().filter(|k| k.contains('#')).cloned().collect();
    for id in parts {
        let base: &str = id.split('#').next().unwrap_or(&id);
        let joins: bool = match (gates.get(base), gates.get(&id)) {
            (Some(b), Some(p)) => b.by_enemies() && p.by_enemies() && b.opens == p.opens,
            _ => false,
        };
        if !joins {
            continue;
        }
        if let Some(p) = gates.remove(&id) {
            if let Some(b) = gates.get_mut(base) {
                b.watches.extend(p.watches);
                b.watches.sort_by(|x, y| x.placement.cmp(&y.placement));
            }
        }
    }
}

fn shadow(gates: &mut Tree<String, Gate>) {
    let free: std::collections::BTreeSet<String> = gates.values().filter(|g| g.qualifies()).flat_map(|g| g.watches.iter().map(|w| w.placement.clone())).collect();
    for g in gates.values_mut().filter(|g| g.by_enemies() && !g.qualifies()) {
        let (kept, moved): (Vec<Watch>, Vec<Watch>) = g.watches.drain(..).partition(|w| !free.contains(&w.placement));
        g.watches = kept;
        g.shadowed_watches = moved;
    }
}

fn refusals(d: &Data) -> Res<()> {
    let cat: Option<Cat> = if d.gates.values().any(|g| g.target.as_ref().is_some_and(|t| t.chest().is_some())) { Some(Cat::parse(crate::slice::data::CATALOG_JSON)?) } else { None };
    for (id, g) in &d.gates {
        if let Some(y) = gl::record(d, cat.as_ref(), g) {
            return Err(gl::refused(&format!("{GATES_FILE} {id}"), y));
        }
    }
    Ok(())
}

fn gate(id: &str, j: &J) -> Res<Gate> {
    let w: String = format!("{GATES_FILE} {id}");
    let w: &str = &w;
    if let Some(f) = OLD_GATE_FIELDS.iter().find(|f| j.get(f).is_some()) {
        return Err(bad(w, f, "is from Schema v1, the old form of the file"));
    }
    let source: Source = if j.get("source").is_some() { must(j, w, "source", word(PLACE_SOURCES), "vanilla or extra")? } else { Source::Vanilla };
    let extra: bool = source == Source::Extra;
    let ts: &[J] = field(j, w, "targets")?.as_arr().ok_or_else(|| gl::refused(w, Gw::Shape))?;
    let ls: &[J] = field(j, w, "locks")?.as_arr().ok_or_else(|| gl::refused(w, Gw::Shape))?;
    if (!extra && (ls.is_empty() || j.get("held").is_some() || j.get("can_be_used").is_some() || j.get("cannot_be_used_reason").is_some())) || (extra && (ts.len() != 1 || !ls.is_empty())) {
        return Err(gl::refused(w, Gw::Shape));
    }
    let at: String = format!("{w} targets");
    let kinds: Vec<String> = ts.iter().map(|t| target_kind(t, &at)).collect::<Res<Vec<String>>>()?;
    let wall_or_chest: Option<(&J, &str)> = ts.first().zip(kinds.first()).filter(|(t, k)| extra && (*k == "chest" || (*k == "wall" && t.get("hash").is_none()))).map(|(t, k)| (t, k.as_str()));
    if extra && wall_or_chest.is_none() {
        return Err(gl::refused(w, Gw::Shape));
    }
    let locks: Vec<String> = ls.iter().map(|l| lock_type(l, &format!("{w} locks"))).collect::<Res<Vec<String>>>()?;
    let can_have: Vec<Lock> = can_have(field(j, w, "can_have")?, w, extra)?;
    let can_use: bool = if extra { must(j, w, "can_be_used", J::as_bool, "true or false")? } else { true };
    if extra {
        let _why_unused: Option<String> = reason(j, w, "can_be_used", "cannot_be_used_reason", can_use)?;
    }
    let held: bool = !can_use;
    let none: Lock = Lock { kind: Lk::Enemies, guard_kind: None, more_kind: None, zone: None };
    let (target, barrier): (Option<Target>, Option<Barrier>) = match wall_or_chest {
        Some((t, "wall")) => {
            let b: Barrier = barrier(t, &at, can_have.iter().find(|l| l.kind == Lk::Enemies).unwrap_or(&none), held)?;
            (Some(Target::Wall { name: b.name.clone(), map: b.map.clone() }), Some(b))
        }
        Some((t, _)) => (Some(chest(t, &at)?), None),
        None => (None, None),
    };
    let can: bool = must(j, w, "can_be_swapped", J::as_bool, "true or false")?;
    let why: Option<String> = reason(j, w, "can_be_swapped", "cannot_be_swapped_reason", can)?;
    maybe(j, w, "challenge", text, "text")?;
    let special: Option<String> = maybe(j, w, "special", text, "text")?;
    let module: Option<String> = maybe(j, w, "module", text, "text")?;
    let souls: Vec<Souls> = souls(id, module.as_deref(), ts, &at)?;
    let silver: Option<Silver> = silver(field(j, w, "can_have")?, module.as_deref(), ts, w)?;
    Ok(Gate {
        special,
        souls,
        silver,
        target,
        locks,
        can_have,
        held,
        id: id.to_string(),
        barrier,
        source,
        setting: if j.get("setting").is_some() { maybe(j, w, "setting", text, "text")? } else { None },
        map: must(j, w, "map", text, "text")?,
        room: maybe(j, w, "room", J::as_i64, "a whole number")?,
        module,
        timed: must(j, w, "timed", J::as_bool, "true or false")?,
        opens: maybe(j, w, "opens", |v: &J| Some(Opens { locations: texts(v.get("locations")?)?, exits: texts(v.get("exits")?)?, entries: texts(v.get("entries")?)? }), "null (not traced) or an object with locations, exits and entries")?,
        watches: must(j, w, "watches", |v: &J| v.as_arr()?.iter().map(watch).collect(), "a list of watched placements")?,
        shadowed_watches: Vec::new(),
        can_be_swapped: can,
        cannot_be_swapped_reason: why,
        beyond_dungeon_door: if j.get("beyond_dungeon_door").is_some() { must(j, w, "beyond_dungeon_door", J::as_bool, "true or false")? } else { false },
        cameras: parse_cameras(j, w)?,
        playtest: parse_playtest(j, w)?,
    })
}

fn parse_cam_view(v: &J) -> Option<CamView> {
    let pos: [f64; 3] = vec3(v.get("pos")?)?;
    let yaw: f64 = v.get("yaw")?.as_f64()?;
    let pitch: f64 = v.get("pitch")?.as_f64()?;
    Some(CamView { pos, yaw, pitch })
}

fn parse_cameras(j: &J, w: &str) -> Res<GateCameras> {
    let Some(c) = j.get("cameras") else {
        return Ok(GateCameras::default());
    };
    if c.as_obj().is_none() {
        return Err(bad(w, "cameras", "is not an object"));
    }
    let trigger: Option<CamView> = if c.get("trigger").is_some() { maybe(c, w, "trigger", parse_cam_view, "a camera object with pos, yaw, pitch")? } else { None };
    let unlock: Option<CamView> = if c.get("unlock").is_some() { maybe(c, w, "unlock", parse_cam_view, "a camera object with pos, yaw, pitch")? } else { None };
    Ok(GateCameras { trigger, unlock })
}

fn parse_playtest(j: &J, w: &str) -> Res<Option<PlaytestSpot>> {
    if j.get("playtest").is_none() {
        return Ok(None);
    }
    maybe(
        j,
        w,
        "playtest",
        |v: &J| Some(PlaytestSpot { pos: vec3(v.get("pos")?)?, yaw: v.get("yaw")?.as_f64()? }),
        "an object with pos and yaw",
    )
}

fn rank(j: &J, w: &str) -> Res<Option<u8>> {
    let Some(v) = j.get("rank") else {
        return Ok(None);
    };
    let want: String = format!("a whole number from {RANK_MIN} to {RANK_MAX}");
    v.as_i64().and_then(|n| u8::try_from(n).ok()).filter(|n| (RANK_MIN..=RANK_MAX).contains(n)).map(Some).ok_or_else(|| bad(w, "rank", &format!("is not {want}")))
}

fn at_least(a: Option<f64>, b: Option<f64>, scale: f64) -> bool {
    matches!((a, b), (Some(a), Some(b)) if a >= b * scale)
}

pub fn offered(s: &Spot) -> Vec<Offer> {
    let near: Option<Offer> = s.nearest_open.filter(|o| o.distance <= REGION + SLACK).map(|o| Offer { anchor: o.anchor, space: o.space });
    s.offers.iter().copied().chain(near).collect()
}

pub fn lands(m: Option<Movement>) -> bool {
    matches!(m, Some(Movement::Flies | Movement::Walks | Movement::Hops | Movement::Hangs | Movement::Swims))
}

pub fn wet(s: &Spot) -> bool {
    s.offers.iter().any(|o| matches!(o.anchor, Anchor::WaterSurface | Anchor::Underwater))
}

pub fn aloft(s: &Spot) -> bool {
    s.floor_drop.is_some_and(|d| d > AIR_DROP) && !wet(s)
}

pub fn why_at(anchors: &[Anchor], needs: Option<&Space>, voids: Option<bool>, water: Option<bool>, moves: Option<Movement>, s: Option<&Spot>, scale: f64) -> Result<(), W> {
    let Some(n) = needs else {
        return Err(W::FitNoSize);
    };
    let Some(s) = s else {
        return Err(W::FitUnmeasured);
    };
    let on: Vec<Offer> = offered(s).into_iter().filter(|o| anchors.contains(&o.anchor)).collect();
    let wide: Vec<&Offer> = on.iter().filter(|o| at_least(o.space.clear_radius, n.clear_radius, scale)).collect();
    if on.is_empty() {
        Err(if anchors == [Anchor::Ceiling] { W::FitRoof } else { W::FitMedium })
    } else if wide.is_empty() {
        Err(W::FitWide)
    } else if !wide.iter().any(|o| at_least(o.space.headroom, n.headroom, scale)) {
        Err(W::FitTall)
    } else if aloft(s) && !lands(moves) {
        Err(W::FitAir)
    } else if voids == Some(true) && s.has_voids == Some(true) {
        Err(W::FitVoid)
    } else if water == Some(true) && s.water_near == Some(true) {
        Err(W::FitWater)
    } else {
        Ok(())
    }
}

fn hover(k: &Kind, s: &Spot, scale: f64) -> Option<(f64, f64)> {
    let m: &Measured = s.measured.as_ref().filter(|m| (k.anchors == [Anchor::Air] || k.ground_lift.is_some()) && m.kind != k.id && !wet(s) && !(m.row.wall && (k.perches || k.anchors.contains(&Anchor::Floor))))?;
    let front: Option<&Pt> = m.row.front.as_ref().map(|f| &f.room);
    if front.is_none() && m.inside {
        return None;
    }
    let q: &Pt = front.unwrap_or(&m.row.spot);
    let drop: Option<f64> = if front.is_some() { q.drop } else { s.floor_drop.map(|d| q.drop.map_or(d, |r| d.min(r))) };
    let today: f64 = k.ground_lift.zip(drop).map_or(0.0, |(l, d)| (l - d).max(0.0));
    let low: f64 = q.drop.map_or(f64::NEG_INFINITY, |d| k.ground_lift.unwrap_or(0.0) - d);
    Some((today.min(low.max(q.roof() - k.body?.height * scale.max(1.0))), q.roof()))
}

pub(crate) fn sunk(k: &Kind, s: &Spot, scale: f64) -> f64 {
    hover(k, s, 1.0).zip(hover(k, s, scale)).map_or(0.0, |(a, b)| a.0 - b.0)
}

pub(crate) fn walled(k: &Kind, s: &Spot) -> bool {
    let holds: bool = k.perches || k.anchors.iter().any(|a| matches!(a, Anchor::Floor | Anchor::Wall | Anchor::Ceiling));
    !holds && s.measured.as_ref().is_some_and(|m| m.kind != k.id && m.row.wall && m.row.front.is_none())
}

pub fn fit_why(k: &Kind, s: Option<&Spot>, scale: f64) -> Result<(), W> {
    why_at(&k.anchors, k.needs.as_ref(), k.enters_voids, k.enters_water, k.movement, s, scale)?;
    if s.is_some_and(|s| walled(k, s)) {
        return Err(W::FitWall);
    }
    match s.and_then(|s| hover(k, s, scale)).zip(k.body) {
        Some(((up, roof), b)) if up + b.height * scale > roof + ROUNDED => Err(W::FitTall),
        _ => Ok(()),
    }
}

pub fn fits_at(k: &Kind, s: Option<&Spot>, scale: f64) -> bool {
    fit_why(k, s, scale).is_ok()
}

pub fn resolve_spot<'a>(k: &Kind, p: &'a Placement, scale: f64) -> Option<ResolvedSpot<'a>> {
    let ground_only: bool = k.anchors.contains(&Anchor::Floor)
        && !k.anchors.contains(&Anchor::Air)
        && !k.anchors.contains(&Anchor::Wall)
        && !k.anchors.contains(&Anchor::Ceiling);
    if ground_only
        && let Some(a) = p.alt_spot.as_ref()
        && fits_at(k, Some(&a.spot), scale)
    {
        return Some(ResolvedSpot::Alt(a));
    }
    if let Some(s) = p.spot.as_ref()
        && fits_at(k, Some(s), scale)
    {
        return Some(ResolvedSpot::Primary(s));
    }
    if let Some(a) = p.alt_spot.as_ref()
        && fits_at(k, Some(&a.spot), scale)
    {
        return Some(ResolvedSpot::Alt(a));
    }
    None
}

pub fn fit_why_on(k: &Kind, p: &Placement, scale: f64) -> Result<(), W> {
    match fit_why(k, p.spot.as_ref(), scale) {
        Ok(()) => Ok(()),
        Err(e) => match p.alt_spot.as_ref() {
            Some(a) if fits_at(k, Some(&a.spot), scale) => Ok(()),
            _ => Err(e),
        },
    }
}

pub fn fits(k: &Kind, p: &Placement) -> bool {
    resolve_spot(k, p, 1.0).is_some()
}

pub const NEEDS_FIXING: &str = "needs fixing: ";

pub fn extra_fill_count() -> usize {
    EXTRA_FILLS.len()
}

fn parse_f64(s: &str, w: &str, f: &str) -> Res<f64> {
    s.parse::<f64>().map_err(|_| bad(w, f, "is not a number"))
}

fn parse_offers(s: &str, w: &str) -> Res<Vec<Offer>> {
    let mut out: Vec<Offer> = Vec::new();
    for part in s.split(';') {
        let mut it: std::str::Split<'_, char> = part.split(',');
        let a: &str = it.next().ok_or_else(|| bad(w, "offers", "is missing anchor"))?;
        let r: &str = it.next().ok_or_else(|| bad(w, "offers", "is missing clear_radius"))?;
        let h: &str = it.next().ok_or_else(|| bad(w, "offers", "is missing headroom"))?;
        if it.next().is_some() {
            return Err(bad(w, "offers", "has extra fields"));
        }
        let anchor: Anchor = ANCHORS.iter().find(|(n, _)| *n == a).map(|(_, x)| *x).ok_or_else(|| bad(w, "offers", "has unknown anchor"))?;
        let cr: f64 = parse_f64(r, w, "clear_radius")?;
        let hr: f64 = parse_f64(h, w, "headroom")?;
        out.push(Offer { anchor, space: Space { clear_radius: Some(cr), headroom: Some(hr) } });
    }
    Ok(out)
}

pub fn extra_fill(index: usize) -> Res<Vec<Placement>> {
    let raw: &[u8] = *EXTRA_FILLS.get(index).ok_or_else(|| E::Msg(format!("enemy data: extra fill {index} out of range (0..{})", EXTRA_FILLS.len())))?;
    let b: Vec<u8> = Zs::new().decompress(raw)?;
    let t: String = String::from_utf8(b).map_err(|e| E::Msg(format!("enemy data: extra fill {index}: invalid utf-8: {e}")))?;
    let d: &Data = data()?;
    let mut out: Vec<Placement> = Vec::new();
    for (i, line) in t.lines().enumerate() {
        if line.is_empty() {
            continue;
        }
        let w: String = format!("enemy_extras/{index}.tsv line {}", i + 1);
        let w: &str = &w;
        let c: Vec<&str> = line.split('\t').collect();
        if c.len() != 11 {
            return Err(E::Msg(format!("enemy data: {w}: expected 11 columns, got {}", c.len())));
        }
        let room: Option<i64> = if c[2].is_empty() {
            None
        } else {
            Some(c[2].parse::<i64>().map_err(|_| bad(w, "room", "is not a whole number"))?)
        };
        let age: Age = AGES.iter().find(|(n, _)| *n == c[3]).map(|(_, x)| *x).ok_or_else(|| bad(w, "age", "is not child, adult or both"))?;
        let x: f64 = parse_f64(c[5], w, "x")?;
        let y: f64 = parse_f64(c[6], w, "y")?;
        let z: f64 = parse_f64(c[7], w, "z")?;
        let rot_y: f64 = parse_f64(c[8], w, "rot_y")?;
        let fd: f64 = parse_f64(c[9], w, "floor_drop")?;
        let offers: Vec<Offer> = parse_offers(c[10], w)?;
        let water_near: bool = offers.iter().any(|o| matches!(o.anchor, Anchor::WaterSurface | Anchor::Underwater));
        let voids: bool = d.voided(c[1], room, [x, y, z]);
        out.push(Placement {
            id: c[0].to_string(),
            hash: None,
            source: Source::Extra,
            origin: Origin::Generated,
            gate: None,
            setting: Some("more_enemies".to_string()),
            shuffle: true,
            map: c[1].to_string(),
            room,
            age,
            kind: c[4].to_string(),
            scale: None,
            scope: Scope::Enemy,
            pos: [x, y, z],
            rot_y,
            spot: Some(Spot { offers, floor_drop: Some(fd), water_depth: None, nearest_open: None, has_voids: Some(voids), offers_from: "point".to_string(), water_near: Some(water_near), measured: None }),
            alt_spot: None,
            drop: None,
            can_be_swapped: true,
            cannot_be_swapped_reason: None,
            always: false,
            behavior: None,
            generated: None,
            region: None,
            item_spot: None,
            requires: None,
            soul_exempt: false,
            soul_exempt_reason: None,
        });
    }
    Ok(out)
}

pub fn data() -> Res<&'static Data> {
    static D: Once<Result<Data, String>> = Once::new();
    match D.get_or_init(|| Data::parse(KINDS, PLACEMENTS, GATES).map_err(|e| e.to_string())) {
        Ok(d) => Ok(d),
        Err(e) => Err(E::Msg(e.clone())),
    }
}

impl Data {
    pub fn parse(kinds: &str, placements: &str, gates: &str) -> Res<Data> {
        let mut d: Data = Data::default();
        let kj: J = parsed(kinds, KINDS_FILE)?;
        for (id, j) in entries(&kj, KINDS_FILE)? {
            d.kinds.insert(id.clone(), kind(id, j)?);
        }
        let pj: J = parsed(placements, PLACEMENTS_FILE)?;
        let list: &[J] = pj.as_arr().ok_or_else(|| E::Msg(format!("enemy data: {PLACEMENTS_FILE}: the top level is not a list")))?;
        for (i, j) in list.iter().enumerate() {
            let mut p: Placement = placement(i, j)?;
            let Some(own) = d.kinds.get(&p.kind) else {
                return Err(bad(&format!("{PLACEMENTS_FILE} {}", p.id), "kind", &format!("{} is not in {KINDS_FILE}", p.kind)));
            };
            if let (Some(s), Some(row)) = (p.spot.as_mut(), points()?.get(&p.id)) {
                let room: Option<f64> = row.spot.head.or(row.spot.up);
                let inside: bool = own.anchors.contains(&Anchor::Floor) && room.zip(own.body).is_some_and(|(r, b)| r < b.height);
                s.measured = Some(Measured { kind: p.kind.clone(), inside, row });
            }
            if d.ids.insert(p.id.clone(), d.placements.len()).is_some() {
                return Err(bad(&format!("{PLACEMENTS_FILE} {}", p.id), "id", "occurs twice"));
            }
            if !p.can_be_swapped && p.source == Source::Vanilla {
                let h: u64 = p.hash.ok_or_else(|| bad(&format!("{PLACEMENTS_FILE} {}", p.id), "can_be_swapped", "is false on a placement with no hash"))?;
                d.keeps.entry(h).or_insert(d.placements.len());
            }
            if let Some(h) = p.hash {
                d.hashes.entry(h).or_default().push(d.placements.len());
            }
            d.placements.push(p);
        }
        let holed: Vec<&Placement> = d.placements.iter().filter(|p| p.spot.as_ref().is_some_and(|s| s.has_voids == Some(true))).collect();
        d.voids = holed.iter().filter(|p| p.room.is_some()).map(|p| (p.map.clone(), p.room)).collect();
        d.void_pts = holed.iter().filter(|p| p.room.is_none() && p.source == Source::Vanilla).map(|p| (p.map.clone(), p.pos)).collect();
        let marks: Vec<bool> = d.placements.iter().map(|p| p.source == Source::Extra && d.voided(&p.map, p.room, p.pos)).collect();
        for (p, _) in d.placements.iter_mut().zip(marks).filter(|(_, m)| *m) {
            if let Some(s) = p.spot.as_mut() {
                s.has_voids = Some(true);
            }
        }
        let mounted: Vec<&str> = d.placements.iter().filter(|p| p.spot.as_ref().and_then(|s| s.measured.as_ref()).is_some_and(|m| m.row.wall)).map(|p| p.kind.as_str()).collect();
        for k in d.kinds.values_mut() {
            k.perches = mounted.contains(&k.base.as_deref().unwrap_or(&k.id));
        }
        let gj: J = parsed(gates, GATES_FILE)?;
        for (id, j) in entries(&gj, GATES_FILE)? {
            let g: Gate = gate(id, j).map_err(|e| E::Msg(format!("{e} (gates follow Schema v2 of {GATES_SPEC})")))?;
            if let Some(m) = g.watches.iter().find(|m| !d.ids.contains_key(&m.placement)) {
                return Err(bad(&format!("{GATES_FILE} {id}"), "watches", &format!("names {}, not in {PLACEMENTS_FILE}", m.placement)));
            }
            d.gates.insert(id.clone(), g);
        }
        fold(&mut d.gates);
        shadow(&mut d.gates);
        refusals(&d)?;
        Ok(d)
    }

    fn voided(&self, map: &str, room: Option<i64>, at: [f64; 3]) -> bool {
        match room {
            Some(_) => self.voids.contains(&(map.to_string(), room)),
            None => self.void_pts.iter().any(|(m, v)| m == map && (v[0] - at[0]).hypot(v[2] - at[2]) <= VOID_REACH),
        }
    }

    pub fn kind(&self, id: &str) -> Option<&Kind> {
        self.kinds.get(id)
    }

    pub fn placement(&self, id: &str) -> Option<&Placement> {
        self.ids.get(id).map(|i| &self.placements[*i])
    }

    pub fn by_hash(&self, h: u64) -> Option<&Placement> {
        self.hashes.get(&h).and_then(|v| v.first()).map(|i| &self.placements[*i])
    }

    pub fn at_hash(&self, h: u64) -> Vec<&Placement> {
        self.hashes.get(&h).map(|v| v.iter().map(|i| &self.placements[*i]).filter(|p| p.scope != Scope::DreamWorld).collect()).unwrap_or_default()
    }

    pub fn keep(&self, h: u64) -> Option<&str> {
        self.keeps.get(&h).and_then(|i| self.placements[*i].cannot_be_swapped_reason.as_deref())
    }

    pub fn kept(&self) -> Vec<&Placement> {
        self.placements.iter().filter(|p| !p.can_be_swapped).collect()
    }

    pub fn gate(&self, id: &str) -> Option<&Gate> {
        self.gates.get(id)
    }

    pub fn fits(&self, kind: &str, placement: &str) -> bool {
        self.kind(kind).zip(self.placement(placement)).is_some_and(|(k, p)| fits(k, p))
    }

    pub fn can_be_randomly_placed(&self, kind: &str) -> bool {
        self.kind(kind).is_some_and(|k| k.can_be_randomly_placed)
    }

    pub fn can_be_hand_placed(&self, kind: &str) -> bool {
        self.kind(kind).is_some_and(|k| k.can_be_hand_placed)
    }

    pub fn links_not_needed(&self, kind: &str) -> bool {
        self.kind(kind).is_some_and(|k| k.links_not_needed.is_some())
    }

    pub fn placeable(&self) -> Vec<&Kind> {
        self.kinds.values().filter(|k| k.can_be_randomly_placed).collect()
    }

    pub fn rank(&self, kind: &str) -> Option<u8> {
        self.kinds.get(kind).and_then(|k| k.rank)
    }

    pub fn ground_y(&self, kind: &str, h: u64, y: f64) -> Option<f64> {
        self.lifted(kind, self.by_hash(h)?.spot.as_ref()?, y)
    }

    pub(crate) fn lifted(&self, kind: &str, s: &Spot, y: f64) -> Option<f64> {
        let k: &Kind = self.kind(kind)?;
        let up: f64 = match hover(k, s, 1.0) {
            Some((up, _)) => up,
            None => (k.ground_lift? - s.floor_drop?).max(0.0),
        };
        (up.abs() > SLACK).then_some(y + up)
    }

    pub fn lifted_at(&self, kind: &str, id: &str, y: f64) -> f64 {
        self.placement(id).and_then(|p| p.spot.as_ref()).and_then(|s| self.lifted(kind, s, y)).unwrap_or(y)
    }

    pub fn lifted_on(&self, kind: &str, p: &Placement) -> f64 {
        p.spot.as_ref().and_then(|s| self.lifted(kind, s, p.pos[1])).unwrap_or(p.pos[1])
    }

    pub fn self_misfits(&self) -> Vec<&Placement> {
        self.placements
            .iter()
            .filter(|p| p.scope == Scope::Enemy)
            .filter(|p| self.kind(&p.kind).is_some_and(|k| resolve_spot(k, p, p.scale.unwrap_or(1.0)).is_none()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const KIND: &str = r#"{"name": "K", "source": "vanilla", "type": "ordinary", "base": null, "family": "K", "soul": null, "can_kill": null, "dies_by_sword": null, "dies_by_bomb": null, "dies_by_boomerang": null, "dies_by_stick": null, "dies_by_slingshot": null, "dies_by_hammer": null, "dies_by_dins_fire": null, "dies_by_hookshot": null, "dies_by_shield": null, "dies_by_bow": null, "dies_by_fire_arrows": null, "movement": "walks", "anchors": ["floor"], "body": null, "scale": null, "needs": {"clear_radius": 1.0, "headroom": 2.0}, "enters_voids": null, "spawns_alone": true, "companions": [], "joint_count": 0, "drops": null, "outputs": null, "can_be_randomly_placed": RAND, "can_be_hand_placed": HAND}"#;

    #[test]
    fn an_added_gate_without_a_chest_or_a_built_wall_is_refused_by_name() {
        let t: &str = r#"{"source": "extra", "map": "M", "room": null, "module": null, "opens": null, "timed": false, "watches": [], "targets": [{"kind": "door", "hash": "0000000000000001"}], "locks": [], "can_have": {}, "can_be_swapped": true, "cannot_be_swapped_reason": null, "challenge": null, "special": null, "can_be_used": false, "cannot_be_used_reason": "test"}"#;
        let j: J = parsed(t, "t").unwrap();
        let e: String = gate("extra/gate_99", &j).unwrap_err().to_string();
        assert!(e.contains("extra/gate_99") && e.contains("refused shape"), "{e}");
        let v: J = parsed(&t.replace("\"extra\"", "\"vanilla\"").replace("\"locks\": []", r#""locks": [{"type": "switch"}]"#).replace(r#", "can_be_used": false, "cannot_be_used_reason": "test""#, ""), "t").unwrap();
        let g: Gate = gate("X/y", &v).unwrap();
        assert!(g.barrier.is_none() && g.target.is_none() && !g.by_enemies() && !g.qualifies());
    }

    fn one_kind(can: &str) -> String {
        one_kind_flags(can, can)
    }

    fn one_kind_flags(random: &str, hand: &str) -> String {
        format!("{{\"Enemy_K\": {}}}", KIND.replace("RAND", random).replace("HAND", hand))
    }

    #[test]
    fn kind_soul_and_filter_key_cover_every_placeable_kind_and_refuse_unknown() {
        let base: Data = Data::parse(&one_kind("true"), "[]", "{}").unwrap();
        let bk: &Kind = base.kind("Enemy_K").unwrap();
        assert_eq!(bk.soul, None);
        assert_eq!(bk.filter_key(), OTHER_SOUL);
        for (s, _, tip) in SOULS {
            assert!(!tip.is_empty(), "soul {s} has empty tip");
            if *s == OTHER_SOUL {
                continue;
            }
            let k: String = one_kind("true").replace(r#""soul": null"#, &format!(r#""soul": "{s}""#));
            let parsed_d: Data = Data::parse(&k, "[]", "{}").unwrap();
            let pk: &Kind = parsed_d.kind("Enemy_K").unwrap();
            assert_eq!(pk.soul.as_deref(), Some(*s));
            assert_eq!(pk.filter_key(), *s);
        }
        let bad_k: String = one_kind("true").replace(r#""soul": null"#, r#""soul": "not_a_soul""#);
        let err: String = Data::parse(&bad_k, "[]", "{}").unwrap_err().to_string();
        assert!(err.contains("soul"), "{err}");
        let d: &Data = data().unwrap();
        assert_eq!(SOULS.len(), 41);
        for k in d.placeable() {
            let fk: &str = k.filter_key();
            assert!(SOULS.iter().any(|(s, _, _)| s.eq_ignore_ascii_case(fk)), "{} has unknown filter_key {fk}", k.id);
        }
        for (s, _, _) in SOULS {
            if *s == OTHER_SOUL {
                continue;
            }
            assert!(d.kinds.values().any(|k| k.filter_key().eq_ignore_ascii_case(s)), "soul {s} has no kind in enemy_kinds.json");
        }
    }

    fn spot_of(anchor: Anchor, c: Option<f64>, h: Option<f64>, near: Option<Open>) -> Spot {
        Spot { offers: vec![Offer { anchor, space: Space { clear_radius: c, headroom: h } }], floor_drop: None, water_depth: None, nearest_open: near, has_voids: None, offers_from: "region".to_string(), water_near: None, measured: None }
    }

    #[test]
    fn every_data_file_loads_and_ids_are_found() {
        let d: &Data = data().unwrap();
        let ranked: usize = d.kinds.values().filter(|k| k.rank.is_some()).count();
        println!("kinds {} placements {} gates {} ranks {ranked}", d.kinds.len(), d.placements.len(), d.gates.len());
        assert_eq!((d.kinds.len(), d.placements.len(), d.gates.len()), (371, 1091, 322));
        assert_eq!(ranked, 160);
        let split: Vec<&Placement> = d.placements.iter().filter(|p| p.source == Source::Vanilla && p.id.contains('/')).collect();
        for p in &split {
            assert_eq!(d.placement(&p.id).map(|x| &x.id), Some(&p.id));
            assert_eq!(p.hash.map(|h| format!("{h:x}")), p.id.split('/').next().map(|s| s.trim_start_matches('0').to_string()));
        }
        let first: &Placement = &d.placements[0];
        assert_eq!(d.placement(&first.id), Some(first));
        assert_eq!(d.kind("Enemy_Keese").map(|k| k.name.as_str()), Some(d.kinds["Enemy_Keese"].name.as_str()));
        assert!(d.kind("Enemy_Nobody").is_none() && d.placement("nobody").is_none());
        assert!(d.gates.values().all(|g| g.watches.iter().all(|w| d.placement(&w.placement).is_some())));
    }

    fn placed_in_ten_seeds(kinds: &[&str]) -> [usize; 3] {
        use crate::enemy_rando::plan as pl;
        let d: &Data = data().unwrap();
        let gates: Vec<(u8, u32)> = (0..40).map(|id| (id, 0)).collect();
        let swapped = |ps: &[pl::Pick]| -> usize { ps.iter().filter(|p| kinds.contains(&p.to.as_str()) && p.to != p.from).count() };
        let mut n: [usize; 3] = [0; 3];
        for i in 0..10 {
            for mix in crate::enemy_rando::swap_mix::MODES.iter().copied() {
                let seed: String = format!("erA{i}");
                let picks: Vec<pl::Pick> = pl::plan(&seed, mix, d, &[]).unwrap();
                let guards: Vec<pl::Pick> = pl::extra_gate_picks_drawn(&seed, mix, &gates, d, &[], None).unwrap();
                let adds: Vec<pl::Add> = pl::extras(&seed, mix, 900, d).unwrap();
                n[0] += swapped(&picks);
                n[1] += swapped(&guards);
                n[2] += adds.iter().filter(|a| kinds.contains(&a.kind.as_str())).count();
            }
        }
        println!("{kinds:?} placed by [Random Enemies, Enemy Gates, More Enemies]: {n:?}");
        n
    }

    #[test]
    fn ten_seeds_place_no_stopped_kind() {
        assert_eq!(placed_in_ten_seeds(&["Enemy_Moblin_Club", "Enemy_Bubble_Blue", "Enemy_Bubble_Green_Big", "Enemy_Leever_Fixed"]), [0; 3]);
    }

    #[test]
    fn bug_a_red_bubble_waits_unseen_where_the_randomizer_put_it() {
        const RED: &str = "Enemy_Bubble_Red";
        assert_eq!(placed_in_ten_seeds(&[RED]), [0; 3]);
        let k: &Kind = data().unwrap().kind(RED).unwrap();
        assert!(!k.can_be_hand_placed && k.cannot_be_placed_reason.is_some());
        assert!(!SOULS.iter().any(|(_, _, tip)| tip.contains("Red Bubble")), "Allowed Enemies names a kind no setting can add");
    }

    #[test]
    fn the_fit_rule_gives_the_checkers_self_fit_count() {
        let d: &Data = data().unwrap();
        let scoped: usize = d.placements.iter().filter(|p| p.scope == Scope::Enemy).count();
        let misfits: Vec<&Placement> = d.self_misfits();
        for p in &misfits {
            println!("MISFIT {} {} ({} room {:?})", p.id, p.kind, p.map, p.room);
        }
        let open: Vec<&Placement> = d.placements.iter().filter(|p| p.scope == Scope::Enemy && p.can_be_swapped).collect();
        for k in d.placeable() {
            println!("FITS {} at {} of {} swappable spots", k.id, open.iter().filter(|p| fits(k, p)).count(), open.len());
        }
        assert_eq!((scoped, misfits.len()), (1091, 16));
        let fit: &Placement = d.placements.iter().find(|p| p.scope == Scope::Enemy && !misfits.contains(p)).unwrap();
        assert!(d.fits(&fit.kind, &fit.id));
        assert!(!d.fits(&misfits[0].kind, &misfits[0].id));
        assert!(!d.fits("Enemy_Nobody", &fit.id) && !d.fits(&fit.kind, "nobody"));
    }

    #[test]
    fn a_spot_fits_at_the_needs_and_not_below_and_never_on_an_unknown() {
        let d: Data = Data::parse(&one_kind("true"), "[]", "{}").unwrap();
        let k: &Kind = d.kind("Enemy_K").unwrap();
        assert!(fits_at(k, Some(&spot_of(Anchor::Floor, Some(1.0), Some(2.0), None)), 1.0));
        assert!(!fits_at(k, Some(&spot_of(Anchor::Floor, Some(0.99), Some(2.0), None)), 1.0));
        assert!(!fits_at(k, Some(&spot_of(Anchor::Floor, Some(1.0), Some(2.0), None)), 1.5));
        assert!(!fits_at(k, Some(&spot_of(Anchor::Floor, None, Some(9.0), None)), 1.0));
        assert!(!fits_at(k, Some(&spot_of(Anchor::Air, Some(9.0), Some(9.0), None)), 1.0));
        assert!(!fits_at(k, None, 1.0));
        let near: Open = Open { pos: [0.0; 3], anchor: Anchor::Floor, distance: 2.0, space: Space { clear_radius: Some(3.0), headroom: Some(3.0) } };
        assert!(fits_at(k, Some(&spot_of(Anchor::Air, Some(9.0), Some(9.0), Some(near))), 1.0));
        let far: Open = Open { distance: REGION + 0.5, ..near };
        assert!(!fits_at(k, Some(&spot_of(Anchor::Air, Some(9.0), Some(9.0), Some(far))), 1.0), "a floor more than 3 m away is not the spot's");
        let blind: Kind = Kind { needs: None, ..k.clone() };
        assert!(!fits_at(&blind, Some(&spot_of(Anchor::Floor, Some(9.0), Some(9.0), None)), 1.0));
    }

    #[test]
    fn a_kind_needing_less_room_than_its_measured_body_is_refused() {
        let with = |body: &str| -> Res<Data> { Data::parse(&one_kind("true").replace(r#""body": null"#, &format!(r#""body": {body}"#)), "[]", "{}") };
        assert!(with(r#"{"radius": 1.0, "height": 2.0}"#).is_ok());
        assert!(with(r#"{"radius": 1.0, "height": 1.5, "rise": 0.5}"#).is_ok());
        let e: String = with(r#"{"radius": 1.2, "height": 2.0}"#).unwrap_err().to_string();
        assert!(e.contains(KINDS_FILE) && e.contains("Enemy_K") && e.contains("field needs has a clear_radius below the body's radius 1.2"), "{e}");
        let e: String = with(r#"{"radius": 1.0, "height": 1.5, "rise": 0.6}"#).unwrap_err().to_string();
        assert!(e.contains("field needs has a headroom below the body's height over its rise or ground lift 2.100"), "{e}");
        let d: &Data = data().unwrap();
        let measured: Vec<&Kind> = d.kinds.values().filter(|k| k.body.is_some() && k.needs.is_some()).collect();
        println!("{} kinds with a measured body and needs, none below the body", measured.len());
        assert!(measured.len() > 100);
        let k: &Kind = d.kind("Enemy_C_KnuckleSilver").unwrap();
        assert_eq!(k.needs, Some(Space { clear_radius: Some(1.0), headroom: Some(2.763) }));
        let s: &Kind = d.kind("Enemy_Stalfos").unwrap();
        assert_eq!((s.body.map(|b| b.rise), s.needs.and_then(|n| n.headroom)), (Some(2.0), Some(4.13)));
    }

    #[test]
    fn a_peahat_needs_three_times_its_height_and_an_octorok_stands_only_on_water() {
        let d: &Data = data().unwrap();
        let peahats: Vec<&Kind> = d.kinds.values().filter(|k| k.family == "Peahat" && k.body.is_some()).collect();
        assert!(peahats.len() >= 3);
        for k in &peahats {
            let b: Body = k.body.unwrap();
            assert!((b.rise - 2.0 * b.height).abs() < SLACK && k.needs.and_then(|n| n.headroom).is_some_and(|h| h + SLACK >= 3.0 * b.height), "{}", k.id);
        }
        assert_eq!(d.kind("Enemy_Octorok").unwrap().anchors, [Anchor::WaterSurface]);
    }

    #[test]
    fn bug_a_lifted_kind_at_an_unmeasured_spot_has_headroom_for_its_body_above_the_lift() {
        let with = |lift: &str| -> Res<Data> { Data::parse(&one_kind("true").replace(r#""body": null"#, &format!(r#""body": {{"radius": 1.0, "height": 1.5, "rise": 0.2}}, "ground_lift": {lift}"#)), "[]", "{}") };
        assert!(with("0.5").is_ok());
        let e: String = with("0.6").unwrap_err().to_string();
        assert!(e.contains(KINDS_FILE) && e.contains("Enemy_K") && e.contains("field needs has a headroom below the body's height over its rise or ground lift 2.100"), "{e}");
    }

    #[test]
    fn whether_a_kind_enters_voids_is_known_only_where_seen_and_says_where() {
        let d: &Data = data().unwrap();
        let known: Vec<(&str, Option<bool>)> = d.kinds.values().filter(|k| k.enters_voids.is_some()).map(|k| (k.id.as_str(), k.enters_voids)).collect();
        assert_eq!(known, [("Enemy_C_DarkLink", Some(true)), ("Enemy_C_Leever", Some(true)), ("Enemy_C_LeeverGiant", Some(true)), ("Enemy_C_TektiteRed", Some(true)), ("Enemy_C_TitanTektite", Some(true)), ("Enemy_MiddleBoss_DarkLink", Some(true)), ("Enemy_Spike", Some(true)), ("Enemy_Stalfos", Some(false)), ("Enemy_Tektite_Red", Some(true))]);
        for k in d.kinds.values() {
            assert_eq!(k.enters_voids.is_some(), k.enters_voids_note.as_deref().is_some_and(|n| n.contains("seen") || n.contains("on the user's order")), "{}", k.id);
            if let Some(b) = k.base.as_deref().and_then(|b| d.kind(b)).filter(|b| b.enters_voids.is_some()) {
                assert_eq!(k.enters_voids, b.enters_voids, "{} takes {}'s", k.id, b.id);
            }
        }
        let with = |v: &str| -> Res<Data> { Data::parse(&one_kind("true").replace(r#""enters_voids": null"#, v), "[]", "{}") };
        assert_eq!(with(r#""enters_voids": true, "enters_voids_note": "seen""#).unwrap().kind("Enemy_K").unwrap().enters_voids, Some(true));
        let e: String = with(r#""enters_voids": false"#).unwrap_err().to_string();
        assert!(e.contains(KINDS_FILE) && e.contains("field enters_voids_note is missing, and enters_voids is not null"), "{e}");
        let e: String = with(r#""enters_voids": "yes""#).unwrap_err().to_string();
        assert!(e.contains("field enters_voids is not true, false or null"), "{e}");
        let e: String = with("\"x\": null").unwrap_err().to_string();
        assert!(e.contains("field enters_voids is missing"), "{e}");
    }

    #[test]
    fn bug_a_spike_or_leever_is_placed_in_a_room_with_a_void() {
        let d: &Data = data().unwrap();
        let ks: Vec<&Kind> = d.kinds.values().filter(|k| (k.can_be_randomly_placed || k.can_be_hand_placed) && (k.id.contains("Spike") || k.id.contains("Leever"))).collect();
        let ss: Vec<&Spot> = d.placements.iter().filter(|p| p.can_be_swapped).filter_map(|p| p.spot.as_ref()).collect();
        assert!(ks.len() >= 3 && ss.iter().any(|s| s.has_voids == Some(true)), "{}", ks.len());
        let mut bad: Vec<String> = Vec::new();
        for k in &ks {
            let fits: Vec<&&Spot> = ss.iter().filter(|s| fit_why(k, Some(s), 1.0).is_ok()).collect();
            let void: usize = fits.iter().filter(|s| s.has_voids == Some(true)).count();
            println!("{}: fits {} swappable spots, {} with voids", k.id, fits.len(), void);
            if void > 0 {
                bad.push(format!("{} fits {void} spots with voids", k.id));
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
        let pit: &Placement = d.placements.iter().find(|p| p.id == "d182cfa4dd559382").unwrap();
        assert_eq!((pit.map.as_str(), pit.room), ("SpiritTemple", Some(21)));
        assert_eq!(fit_why(d.kind("Enemy_Spike").unwrap(), pit.spot.as_ref(), 1.0), Err(W::FitVoid));
    }

    #[test]
    fn bug_a_kind_that_enters_voids_is_added_as_an_extra_in_a_room_with_a_void() {
        let d: &Data = data().unwrap();
        let ks: Vec<&Kind> = d.kinds.values().filter(|k| k.enters_voids == Some(true)).collect();
        let holed: Vec<&Placement> = d.placements.iter().filter(|p| p.source == Source::Vanilla && p.spot.as_ref().is_some_and(|s| s.has_voids == Some(true))).collect();
        let rooms: std::collections::BTreeSet<(&str, Option<i64>)> = holed.iter().filter(|p| p.room.is_some()).map(|p| (p.map.as_str(), p.room)).collect();
        let gap = |p: &Placement| -> f64 { holed.iter().filter(|v| v.room.is_none() && v.map == p.map).map(|v| ((v.pos[0] - p.pos[0]).powi(2) + (v.pos[2] - p.pos[2]).powi(2)).sqrt()).fold(f64::INFINITY, f64::min) };
        let fills: Vec<Placement> = (0..extra_fill_count()).map(extra_fill).collect::<Res<Vec<Vec<Placement>>>>().unwrap().concat();
        let all: Vec<&Placement> = d.placements.iter().filter(|p| p.source == Source::Extra).chain(fills.iter()).collect();
        let voided: Vec<&&Placement> = all.iter().filter(|p| if p.room.is_some() { rooms.contains(&(p.map.as_str(), p.room)) } else { gap(p) <= VOID_REACH }).collect();
        let pit: Vec<&&&Placement> = voided.iter().filter(|p| p.map == "SpiritTemple" && p.room == Some(21)).collect();
        let open = |p: &Placement| -> Option<Spot> { p.spot.clone().map(|s| Spot { has_voids: Some(false), ..s }) };
        let null: usize = voided.iter().filter(|p| p.room.is_none()).count();
        let spear: usize = all.iter().filter(|p| p.spot.as_ref().is_some_and(|s| s.has_voids == Some(true)) && open(p).as_ref().is_some_and(crate::custom_enemies::moblin_spear::room_for)).count();
        println!("{} void kinds, {} extra points, {} in rooms with a void ({null} with no room number), {} in SpiritTemple room 21, {spear} refused to the spear Moblin by the void rule", ks.len(), all.len(), voided.len(), pit.len());
        assert!(ks.len() >= 3 && !pit.is_empty());
        let spike: &Kind = d.kind("Enemy_Spike").unwrap();
        let field: Vec<&&Placement> = all.iter().filter(|p| p.map == "HyruleField" && p.room.is_none() && gap(p) > 50.0).collect();
        println!("{} Hyrule Field extra points over 50 m from a void, {} fit a Spike", field.len(), field.iter().filter(|p| fit_why(spike, p.spot.as_ref(), 1.0).is_ok()).count());
        assert!(field.iter().any(|p| fit_why(spike, p.spot.as_ref(), 1.0).is_ok()));
        let mut bad: Vec<String> = Vec::new();
        for (name, from) in [("file", true), ("fill", false)] {
            let mine: Vec<&&&Placement> = voided.iter().filter(|p| d.placement(&p.id).is_some_and(|q| std::ptr::eq(q, ***p)) == from).collect();
            let mut could: usize = 0;
            for k in &ks {
                let n: usize = all.iter().filter(|p| fit_why(k, p.spot.as_ref(), 1.0).is_ok()).count();
                let v: usize = mine.iter().filter(|p| fit_why(k, p.spot.as_ref(), 1.0).is_ok()).count();
                let w: usize = mine.iter().filter(|p| fit_why(k, open(***p).as_ref(), 1.0).is_ok()).count();
                could += w;
                println!("{name}: {}: fits {n} extra points, {v} of {} in rooms with a void ({w} without the void rule)", k.id, mine.len());
                if v > 0 {
                    bad.push(format!("{} fits {v} {name} extra points in rooms with a void", k.id));
                }
            }
            if !from {
                assert!(could > 0, "{name}");
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
        assert!(pit.iter().all(|p| ks.iter().all(|k| fit_why(k, p.spot.as_ref(), 1.0).is_err())));
    }

    #[test]
    fn a_kind_entering_water_is_refused_near_water_and_one_entering_voids_is_not() {
        let mut s: Spot = spot_of(Anchor::Floor, Some(2.0), Some(3.0), None);
        s.water_near = Some(true);
        let with = |v: &str| -> Kind { Data::parse(&one_kind("true").replace(r#""enters_voids": null"#, v), "[]", "{}").unwrap().kind("Enemy_K").unwrap().clone() };
        let wet: Kind = with(r#""enters_voids": null, "enters_water": true, "enters_water_note": "seen stuck""#);
        let dry: Kind = with(r#""enters_voids": true, "enters_voids_note": "seen""#);
        let plain: Kind = with(r#""enters_voids": null"#);
        assert_eq!(fit_why(&wet, Some(&s), 1.0), Err(W::FitWater));
        assert_eq!(fit_why(&dry, Some(&s), 1.0), Ok(()));
        assert_eq!(fit_why(&plain, Some(&s), 1.0), Ok(()));
        s.water_near = Some(false);
        assert_eq!(fit_why(&wet, Some(&s), 1.0), Ok(()));
        s.has_voids = Some(true);
        assert_eq!(fit_why(&dry, Some(&s), 1.0), Err(W::FitVoid));
        assert_eq!(fit_why(&wet, Some(&s), 1.0), Ok(()));
        let e: String = Data::parse(&one_kind("true").replace(r#""enters_voids": null"#, r#""enters_voids": null, "enters_water": true"#), "[]", "{}").unwrap_err().to_string();
        assert!(e.contains("field enters_water_note is missing, and enters_water is not null"), "{e}");
    }

    #[test]
    fn links_not_needed_is_optional_text_saying_why_and_an_empty_or_null_one_is_refused() {
        let with = |v: &str| -> Res<Data> { Data::parse(&one_kind("true").replace(r#""enters_voids": null"#, &format!(r#""enters_voids": null, {v}"#)), "[]", "{}") };
        assert!(!Data::parse(&one_kind("true"), "[]", "{}").unwrap().links_not_needed("Enemy_K"));
        assert!(with(r#""links_not_needed": "only its own room reads them""#).unwrap().links_not_needed("Enemy_K"));
        for bad in [r#""links_not_needed": """#, r#""links_not_needed": null"#, r#""links_not_needed": true"#] {
            let e: String = with(bad).unwrap_err().to_string();
            assert!(e.contains(KINDS_FILE) && e.contains("field links_not_needed"), "{bad}: {e}");
        }
    }

    #[test]
    fn soul_exempt_is_optional_false_when_absent_and_needs_a_reason_on_a_kind() {
        let with = |v: &str| -> Res<Data> { Data::parse(&one_kind("true").replace(r#""enters_voids": null"#, &format!(r#""enters_voids": null, {v}"#)), "[]", "{}") };
        let d: Data = Data::parse(&one_kind("true"), "[]", "{}").unwrap();
        assert!(!d.kind("Enemy_K").unwrap().soul_exempt && d.kind("Enemy_K").unwrap().soul_exempt_reason.is_none());
        let d: Data = with(r#""soul_exempt": true, "soul_exempt_reason": "a shop""#).unwrap();
        assert!(d.kind("Enemy_K").unwrap().soul_exempt);
        assert_eq!(d.kind("Enemy_K").unwrap().soul_exempt_reason.as_deref(), Some("a shop"));
        assert!(!with(r#""soul_exempt": false"#).unwrap().kind("Enemy_K").unwrap().soul_exempt);
        for bad in [r#""soul_exempt": true"#, r#""soul_exempt": true, "soul_exempt_reason": " ""#, r#""soul_exempt": "yes", "soul_exempt_reason": "x""#] {
            let e: String = with(bad).unwrap_err().to_string();
            assert!(e.contains(KINDS_FILE) && e.contains("soul_exempt"), "{bad}: {e}");
        }
    }

    #[test]
    fn soul_exempt_is_optional_false_when_absent_and_needs_a_reason_on_a_placement() {
        let d: Data = kept_by(r#", "can_be_swapped": true"#).unwrap();
        assert!(!d.placements[0].soul_exempt && d.placements[0].soul_exempt_reason.is_none());
        let d: Data = kept_by(r#", "can_be_swapped": true, "soul_exempt": true, "soul_exempt_reason": "step switch""#).unwrap();
        assert!(d.placements[0].soul_exempt);
        assert_eq!(d.placements[0].soul_exempt_reason.as_deref(), Some("step switch"));
        for bad in [r#", "can_be_swapped": true, "soul_exempt": true"#, r#", "can_be_swapped": true, "soul_exempt": true, "soul_exempt_reason": """#, r#", "can_be_swapped": true, "soul_exempt": 1"#] {
            let e: String = kept_by(bad).unwrap_err().to_string();
            assert!(e.contains(PLACEMENTS_FILE) && e.contains("soul_exempt"), "{bad}: {e}");
        }
    }

    #[test]
    fn the_distinct_souls_of_the_kinds_not_exempt_are_the_43_of_the_spec() {
        const SOULS: [&str; 43] = [
            "Anubis", "Armos", "Beamos", "Biri", "Bubble", "Dark_Link", "Dead_Hand", "Deku_Baba", "Dinolfos", "Dodongo", "False_Door", "Flare_Dancer", "Floormaster", "Flying_Pot", "Flying_Tile", "Freezard", "Gerudo", "Gohma_Larvae", "Guay", "Iron_Knuckle", "Keese", "Leever", "Like_Like", "Lizalfos", "Mad_Scrub", "Moblin", "Octorok", "Peahat", "Poe", "ReDead", "Shabom", "Shell_Blade", "Skull_Kid", "Skulltula", "Spike", "Stalchild", "Stalfos", "Stinger", "Tailpasaran", "Tektite", "Torch_Slug", "Wallmaster", "Wolfos",
        ];
        let d: &Data = data().unwrap();
        let got: std::collections::BTreeSet<&str> = d.kinds.values().filter(|k| !k.soul_exempt).filter_map(|k| k.soul.as_deref()).collect();
        let want: std::collections::BTreeSet<&str> = SOULS.iter().copied().collect();
        assert_eq!(got, want);
        assert_eq!(got.len(), 43);
        assert_eq!(d.kind("Enemy_Scrub_Mad").map(|k| (k.soul.as_deref(), k.filter_key())), Some((Some("Mad_Scrub"), "Scrub")));
        assert!(d.kinds.values().filter(|k| k.soul_exempt).all(|k| k.soul_exempt_reason.is_some()));
        assert!(d.placements.iter().filter(|p| p.soul_exempt).all(|p| p.soul_exempt_reason.is_some()));
        println!("SOUL_EXEMPT {} kinds, {} placements", d.kinds.values().filter(|k| k.soul_exempt).count(), d.placements.iter().filter(|p| p.soul_exempt).count());
    }

    #[test]
    fn only_the_kinds_seen_standing_are_placeable_and_every_other_kind_says_why() {
        let d: &Data = data().unwrap();
        let names: Vec<&str> = d.placeable().iter().map(|k| k.id.as_str()).collect();
        println!("PLACEABLE {} of {} kinds", names.len(), d.kinds.len());
        assert!(!names.is_empty() && !d.can_be_randomly_placed("Enemy_Nobody") && !d.can_be_hand_placed("Enemy_Nobody"));
        for k in d.kinds.values() {
            assert!(!(k.can_be_randomly_placed && !k.can_be_hand_placed), "{}", k.id);
            assert!(k.can_be_hand_placed || k.cannot_be_placed_reason.is_some(), "{}", k.id);
            assert!(!(k.can_be_randomly_placed && k.cannot_be_placed_reason.is_some()), "{}", k.id);
            let held: bool = ["IronKnuckle", "Scrub", "Skulltula_Gold", "Enemy_DungeonBoss"].iter().any(|x| k.id.contains(x)) && crate::custom_enemies::knuckles::base_of(&k.id).is_none() && k.id != crate::custom_enemies::mad_scrub::KIND;
            assert!(!(held && k.can_be_randomly_placed), "{}", k.id);
            if k.can_be_randomly_placed {
                assert!(!k.anchors.is_empty() && k.needs.is_some(), "{}", k.id);
            }
        }
        for m in ["Enemy_C_DarkLink", "Enemy_Octorok", "Enemy_ReDead", "Enemy_C_TektiteRed"] {
            assert!(d.can_be_randomly_placed(m) && d.can_be_hand_placed(m), "{m}");
        }
        assert!(!d.can_be_randomly_placed("Enemy_MiddleBoss_DarkLink") && !d.placeable().iter().any(|k| k.id == "Enemy_MiddleBoss_DarkLink"));
        for m in ["Enemy_MiddleBoss_BigOcto", "Enemy_MiddleBoss_Poe_Meg", "Enemy_MiddleBoss_FlareDancer", "Enemy_MiddleBoss_Lizalfos", "Enemy_DeadHand_Hand", "Enemy_Bubble_Blue"] {
            let w: Option<&str> = d.kind(m).and_then(|k| k.cannot_be_placed_reason.as_deref());
            assert!(!d.can_be_randomly_placed(m) && !d.can_be_hand_placed(m) && w.is_some_and(|r| r.starts_with(NEEDS_FIXING)), "{m}: {w:?}");
        }
    }

    #[test]
    fn the_wallmaster_is_held_out_until_its_spawn_is_understood() {
        let d: &Data = data().unwrap();
        let w: &Kind = d.kind("Enemy_Wallmaster").unwrap();
        assert!(!w.can_be_randomly_placed && !w.can_be_hand_placed && !d.placeable().iter().any(|k| k.id == "Enemy_Wallmaster"));
        assert!(d.kind("Enemy_C_Wallmaster").is_some());
    }

    #[test]
    fn the_skullfloortulla_is_held_out_and_the_skullwalltula_stays_in() {
        let d: &Data = data().unwrap();
        let k: &Kind = d.kind(crate::custom_enemies::skullwalltula::CLASS).unwrap();
        assert!(!k.can_be_randomly_placed && !k.can_be_hand_placed && k.cannot_be_placed_reason.is_some());
        assert!(d.can_be_randomly_placed("Enemy_Skullwalltula") && d.can_be_hand_placed("Enemy_Skullwalltula"));
    }

    #[test]
    fn bug_guay_flock_is_not_placeable() {
        let d: &Data = data().unwrap();
        for id in ["Enemy_C_GuayFlock", "Enemy_Guay_Flock", "Enemy_FlockGuayManager"] {
            let k: &Kind = d.kind(id).unwrap();
            assert!(!k.can_be_randomly_placed && !k.can_be_hand_placed && k.cannot_be_placed_reason.is_some(), "{id}");
            assert!(!d.placeable().iter().any(|p| p.id == id), "{id}");
        }
        assert!(d.can_be_randomly_placed("Enemy_Guay") && d.can_be_hand_placed("Enemy_Guay"));
    }

    fn logic_keys(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
        let mut es: Vec<std::path::PathBuf> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
        es.sort();
        for p in es {
            if p.is_dir() {
                logic_keys(&p, out);
                continue;
            }
            let t: String = std::fs::read_to_string(&p).unwrap();
            let f: String = p.file_name().unwrap().to_string_lossy().to_string();
            let mut block: bool = false;
            for l in t.lines() {
                let s: &str = l.trim();
                if s.starts_with("\"locations\"") || s.starts_with("\"events\"") {
                    block = true;
                    continue;
                }
                if s.starts_with('}') {
                    block = false;
                    continue;
                }
                if block && s.starts_with('"') {
                    out.push((s[1..].split('"').next().unwrap_or("").to_string(), f.clone()));
                }
            }
        }
    }

    #[test]
    fn the_logic_names_only_known_enemy_sources() {
        let d: &Data = data().unwrap();
        let dir: std::path::PathBuf = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/logic/World");
        let mut keys: Vec<(String, String)> = Vec::new();
        logic_keys(&dir, &mut keys);
        assert!(keys.len() > 1000, "{}", keys.len());
        let bases: Vec<String> = d.kinds.values().map(|k| k.name.split(" (").next().unwrap_or("").to_string()).filter(|n| !n.is_empty()).collect();
        let mut found: Vec<(String, String, String)> = Vec::new();
        for (k, f) in &keys {
            let mut best: Option<&String> = None;
            for b in &bases {
                if k.starts_with(&format!("{b} ")) && best.is_none_or(|x| x.len() < b.len()) {
                    best = Some(b);
                }
            }
            if let Some(b) = best {
                found.push((k.clone(), f.clone(), b.clone()));
            }
        }
        found.sort();
        found.dedup();
        let names: Vec<String> = found.iter().map(|x| format!("{}|{}", x.0, x.1)).collect();
        assert_eq!(names, vec!["Big Poe Kill|Hyrule Field.json", "Deku Baba Nuts|Deku Tree.json", "Deku Baba Nuts|Forest Temple.json", "Deku Baba Nuts|Kokiri Forest.json", "Deku Baba Sticks|Deku Tree.json", "Deku Baba Sticks|Forest Temple.json", "Deku Baba Sticks|Kokiri Forest.json", "Ganon Trial Clear|Ganons Castle.json", "Ganondorf Hint|Bosses.json"]);
        for base in found.iter().map(|x| x.2.clone()).collect::<std::collections::BTreeSet<String>>() {
            let files: std::collections::BTreeSet<&String> = found.iter().filter(|x| x.2 == base).map(|x| &x.1).collect();
            let ids: Vec<&String> = d.kinds.iter().filter(|(_, k)| k.name.split(" (").next() == Some(base.as_str())).map(|(i, _)| i).collect();
            if ids.iter().all(|id| !d.placements.iter().any(|p| p.kind == **id)) {
                continue;
            }
            let held: std::collections::BTreeSet<&String> = d.placements.iter().filter(|p| ids.contains(&&p.kind) && !p.can_be_swapped && p.cannot_be_swapped_reason.as_deref().is_some_and(|r| !r.is_empty())).map(|p| &p.map).collect();
            assert!(held.len() >= files.len(), "{base}: {} logic files name it, {} maps hold a placement of it out of the swap: {held:?}", files.len(), held.len());
        }
    }

    #[test]
    fn ranks_join_by_kind_id_and_a_kind_without_one_has_none() {
        let d: &Data = data().unwrap();
        assert_eq!(d.rank("Enemy_Amos"), Some(4));
        let bare: &Kind = d.kinds.values().find(|k| k.rank.is_none()).unwrap();
        assert_eq!(d.rank(&bare.id), None);
        assert_eq!(d.rank("Enemy_Nobody"), None);
        assert!(d.kinds.values().filter_map(|k| k.rank).all(|r| (RANK_MIN..=RANK_MAX).contains(&r)));
    }

    #[test]
    fn a_bad_file_is_an_error_naming_the_file_and_the_field() {
        let no_can: String = format!("{{\"Enemy_K\": {}}}", KIND.replace(", \"can_be_randomly_placed\": RAND, \"can_be_hand_placed\": HAND", ""));
        let e: String = Data::parse(&no_can, "[]", "{}").unwrap_err().to_string();
        assert!(e.contains(KINDS_FILE) && e.contains("Enemy_K") && e.contains("field can_be_randomly_placed is missing"), "{e}");
        let e: String = Data::parse(&one_kind("false"), "[]", "{}").unwrap_err().to_string();
        assert!(e.contains("field cannot_be_placed_reason is missing, and can_be_hand_placed is false"), "{e}");
        let e: String = Data::parse(&one_kind("\"yes\""), "[]", "{}").unwrap_err().to_string();
        assert!(e.contains("field can_be_randomly_placed is not"), "{e}");
        let e: String = Data::parse(&one_kind_flags("true", "false"), "[]", "{}").unwrap_err().to_string();
        assert!(e.contains("can_be_randomly_placed") && e.contains("can_be_hand_placed is false"), "{e}");
        let hand_only: Data = Data::parse(&one_kind_flags("false", "true"), "[]", "{}").unwrap();
        assert!(!hand_only.can_be_randomly_placed("Enemy_K") && hand_only.can_be_hand_placed("Enemy_K") && hand_only.placeable().is_empty());
        let ok: String = one_kind("true");
        let ranked: String = one_kind("true").replace(r#""name": "K", "#, r#""name": "K", "rank": RANK, "#);
        assert_eq!(Data::parse(&ranked.replace("RANK", "10"), "[]", "{}").unwrap().rank("Enemy_K"), Some(10));
        assert_eq!(Data::parse(&ok, "[]", "{}").unwrap().rank("Enemy_K"), None);
        for r in ["11", "0", "2.5", "\"4\"", "null"] {
            let e: String = Data::parse(&ranked.replace("RANK", r), "[]", "{}").unwrap_err().to_string();
            assert!(e.contains(KINDS_FILE) && e.contains("Enemy_K") && e.contains("field rank is not a whole number from 1 to 10"), "{r}: {e}");
        }
        let e: String = Data::parse(&ok, r#"[{"id": "a", "can_be_swapped": true}]"#, "{}").unwrap_err().to_string();
        assert!(e.contains(PLACEMENTS_FILE) && e.contains(" a: field hash is missing"), "{e}");
        let e: String = Data::parse(&ok, "[", "{}").unwrap_err().to_string();
        assert!(e.contains(PLACEMENTS_FILE), "{e}");
        let e: String = Data::parse(&ok, "[]", &GATE.replace("OPENS", "null").replace("\"room\": null, ", "")).unwrap_err().to_string();
        assert!(e.contains(GATES_FILE) && e.contains("field room is missing") && e.contains(GATES_SPEC), "{e}");
    }

    const GATE: &str = r#"{"M/1": {"map": "M", "room": null, "module": null, "timed": false, "opens": OPENS, "watches": [], "targets": [{"kind": "door", "hash": "0000000000000001"}], "locks": [{"type": "enemies"}], "can_have": {}, "can_be_swapped": true, "cannot_be_swapped_reason": null, "challenge": null, "special": null}}"#;
    const OLD_GATE: &str = r#"{"M/1": {"map": "M", "room": null, "module": null, "timed": false, "opens": null, "watches": [], "requires": null, "is_gate": true, "not_a_gate_reason": null, "guards_can_be_swapped": true, "guards_cannot_be_swapped_reason": null}}"#;

    #[test]
    fn a_gate_in_the_old_form_is_refused_with_the_spec_named() {
        let ok: String = one_kind("true");
        let e: String = Data::parse(&ok, "[]", OLD_GATE).unwrap_err().to_string();
        println!("OLD FORM: {e}");
        assert!(e.contains(GATES_FILE) && e.contains("M/1") && e.contains("Schema v1") && e.contains(GATES_SPEC), "{e}");
        for f in OLD_GATE_FIELDS {
            let old: String = GATE.replace("OPENS", "null").replace("\"timed\"", &format!("\"{f}\": null, \"timed\""));
            let e: String = Data::parse(&ok, "[]", &old).unwrap_err().to_string();
            assert!(e.contains(&format!("field {f} is from Schema v1")) && e.contains(GATES_SPEC), "{f}: {e}");
        }
        assert!(Data::parse(&ok, "[]", &GATE.replace("OPENS", "null")).is_ok());
    }

    #[test]
    fn an_enemies_gate_that_can_be_swapped_counts_only_guards_that_can_be() {
        let d: &Data = data().unwrap();
        let raw: J = parsed(GATES, GATES_FILE).unwrap();
        let mut wrong: Vec<String> = Vec::new();
        let mut checked: usize = 0;
        for (id, g) in entries(&raw, GATES_FILE).unwrap() {
            let enemies: bool = g.get("locks").and_then(J::as_arr).unwrap().iter().any(|l| l.get("type").and_then(J::as_str) == Some(gl::ENEMIES));
            if g.get("source").and_then(J::as_str) == Some("extra") || !enemies || g.get("can_be_swapped").and_then(J::as_bool) != Some(true) {
                continue;
            }
            checked += 1;
            for w in g.get("watches").and_then(J::as_arr).unwrap() {
                let p: &str = w.get("placement").and_then(J::as_str).unwrap();
                if w.get("counted").and_then(J::as_bool) == Some(true) && d.placement(p).is_some_and(|x| !x.can_be_swapped) {
                    wrong.push(format!("{id}: {p}"));
                }
            }
        }
        println!("SWAPPABLE enemies gates checked: {checked}");
        assert!(checked > 0 && wrong.is_empty(), "can_be_swapped is true but a counted guard cannot be swapped: {wrong:?}");
    }

    #[test]
    fn a_split_room_loads_as_one_gate_and_a_fixed_gate_does_not_hold_a_guard_another_gate_swaps() {
        let d: &Data = data().unwrap();
        let ids = |g: &Gate| -> Vec<String> { g.watches.iter().map(|w| w.placement.clone()).collect() };
        let gtg: &Gate = d.gate("GerudoTrainingGround/GerudoTrainingGround_Level_Room_03_Prefab_9aa9").unwrap();
        let jabu: &Gate = d.gate("InsideJabuJabuBelly/InsideJabuJabuBelly_Level_Room_08_Prefab_da71").unwrap();
        assert_eq!(ids(gtg), ["179c11d66d11584d", "4701ac950da685ba", "5c68565daaa00f8f", "75ea604bc3edb8b3", "7c4da02c124c27df", "885322e72c3749e9", "eb851e9f9e513d1a", "eeec48c556250c8d"]);
        assert_eq!((ids(jabu), jabu.can_be_swapped), (vec!["00318ae0175d94a1".to_string(), "315d3ae3f96db58c".to_string(), "dc2c5f2130084b8c".to_string()], true));
        assert!(d.gates.keys().all(|k| !k.ends_with("#reverse") && !k.ends_with("#tentacle")));
        assert!(d.gate("GerudoTrainingGround/GerudoTrainingGround_Level_Room_04_Prefab_5200").is_some_and(|g| g.by_enemies() && g.watches.is_empty()));
        let swapped: std::collections::BTreeSet<&str> = d.gates.values().filter(|g| g.qualifies()).flat_map(|g| g.watches.iter().map(|w| w.placement.as_str())).collect();
        assert!(d.gates.values().filter(|g| !g.qualifies()).all(|g| g.watches.iter().all(|w| !swapped.contains(w.placement.as_str()))));
        assert!(crate::enemy_rando::plan::gate_keeps(d).keys().all(|k| !swapped.contains(k)));
        assert!(d.gates.values().filter(|g| !g.by_enemies()).all(|g| g.watches.is_empty() && g.target.is_none()));
    }

    #[test]
    fn bug_shadowed_gates_preserve_shadowed_watches_without_freezing_guards() {
        let d: &Data = data().unwrap();
        let gtg: &Gate = d.gate("GerudoTrainingGround/GerudoTrainingGround_Level_Room_04_Prefab_5b81").unwrap();
        assert!(gtg.watches.is_empty());
        assert_eq!(gtg.shadowed_watches.len(), 8);
        let keeps: std::collections::HashMap<&str, crate::enemy_rando::plan::Keep> = crate::enemy_rando::plan::gate_keeps(d);
        assert!(gtg.shadowed_watches.iter().all(|w| !keeps.contains_key(w.placement.as_str())));
    }

    #[test]
    fn bug_every_vanilla_enemies_gate_has_at_least_one_watch() {
        let d: &Data = data().unwrap();
        let empty: Vec<&str> = d
            .gates
            .values()
            .filter(|g| g.source == Source::Vanilla && g.by_enemies() && g.watches.is_empty() && g.shadowed_watches.is_empty())
            .map(|g| g.id.as_str())
            .collect();
        assert!(empty.is_empty(), "vanilla enemies gates with no watches: {empty:?}");
    }

    #[test]
    fn feat_a_kind_loads_its_joint_count_and_a_kind_without_one_fails_to_load() {
        let d: &Data = data().unwrap();
        assert_eq!(d.kind("Enemy_DeadHand").map(|k| k.joint_count), Some(117));
        assert_eq!(d.kind("Enemy_Dekubaba").map(|k| k.joint_count), Some(78));
        for k in d.kinds.values().filter(|k| k.id.starts_with("Enemy_C_")) {
            let Some(b) = k.base.as_deref().and_then(|b| d.kind(b)) else {
                continue;
            };
            let want: u32 = if k.id == "Enemy_C_DeadHandSolo" { 45 } else { b.joint_count };
            assert_eq!(k.joint_count, want, "{}", k.id);
        }
        let e: String = Data::parse(&one_kind("true").replace(r#""joint_count": 0, "#, ""), "[]", "{}").unwrap_err().to_string();
        assert!(e.contains(KINDS_FILE) && e.contains("Enemy_K") && e.contains("field joint_count is missing"), "{e}");
        for v in ["null", "-1", "2.5", "\"3\""] {
            let e: String = Data::parse(&one_kind("true").replace(r#""joint_count": 0"#, &format!(r#""joint_count": {v}"#)), "[]", "{}").unwrap_err().to_string();
            assert!(e.contains("field joint_count is"), "{v}: {e}");
        }
        assert_eq!(Data::parse(&one_kind("true").replace(r#""joint_count": 0"#, r#""joint_count": 7"#), "[]", "{}").unwrap().kind("Enemy_K").map(|k| k.joint_count), Some(7));
    }

    #[test]
    fn a_gate_opens_null_when_not_traced_and_an_empty_object_when_it_guards_nothing() {
        let ok: String = one_kind("true");
        let with = |o: &str| -> Res<Data> { Data::parse(&ok, "[]", &GATE.replace("OPENS", o)) };
        assert_eq!(with("null").unwrap().gate("M/1").unwrap().opens, None);
        let none: Opens = Opens { locations: Vec::new(), exits: Vec::new(), entries: Vec::new() };
        assert_eq!(with(r#"{"locations": [], "exits": [], "entries": []}"#).unwrap().gate("M/1").unwrap().opens, Some(none));
        for bad in [r#""unknown""#, r#"{"locations": []}"#] {
            let e: String = with(bad).unwrap_err().to_string();
            assert!(e.contains(GATES_FILE) && e.contains("field opens is not null (not traced)"), "{bad}: {e}");
        }
        let e: String = Data::parse(&ok, "[]", &GATE.replace("\"opens\": OPENS, ", "")).unwrap_err().to_string();
        assert!(e.contains("field opens is missing"), "{e}");
        let schema: J = parsed(include_str!("../../../../data/schemas/gates.schema.json"), "schema").unwrap();
        let o: &J = schema.get("$defs").and_then(|x| x.get("gate")).and_then(|x| x.get("properties")).and_then(|x| x.get("opens")).unwrap();
        assert_eq!(texts(o.get("type").unwrap()).unwrap(), ["object", "null"]);
        assert_eq!(texts(o.get("required").unwrap()).unwrap(), ["locations", "exits", "entries"]);
        let d: &Data = data().unwrap();
        let untraced: usize = d.gates.values().filter(|g| g.opens.is_none()).count();
        let nothing: usize = d.gates.values().filter(|g| g.opens.as_ref().is_some_and(|o| o.locations.is_empty() && o.exits.is_empty() && o.entries.is_empty())).count();
        println!("GATES {} in the data: {untraced} not traced, {nothing} traced as guarding nothing", d.gates.len());
    }

    #[test]
    fn feat_gate_cameras_and_playtest_parse_cleanly() {
        let raw: String = GATE.replace("OPENS", "null").replace(
            "\"timed\"",
            "\"cameras\": {\"trigger\": {\"pos\": [1, 2, 3], \"yaw\": 0.5, \"pitch\": -0.2}, \"unlock\": null}, \"playtest\": {\"pos\": [4, 5, 6], \"yaw\": 90}, \"timed\"",
        );
        let d: Data = Data::parse(&one_kind("true"), "[]", &raw).unwrap();
        let g: &Gate = d.gates.values().next().unwrap();
        assert_eq!(g.cameras.trigger, Some(CamView { pos: [1.0, 2.0, 3.0], yaw: 0.5, pitch: -0.2 }));
        assert_eq!(g.cameras.unlock, None);
        assert_eq!(g.playtest, Some(PlaytestSpot { pos: [4.0, 5.0, 6.0], yaw: 90.0 }));
    }

    const PLACE: &str = r#"[{"id": "1", "hash": "1", "source": "vanilla", "origin": "vanilla", "setting": null, "shuffle": true, "map": "M", "room": null, "age": "both", "kind": "Enemy_K", "scale": null, "scope": "enemy", "pos": [0, 0, 0], "rot_y": 0, "spot": null, "drop": {"location": null}KEEP}]"#;
    #[test]
    fn the_origin_and_the_gate_of_every_placement_agree_with_its_source_and_setting() {
        let d: &Data = data().unwrap();
        for p in &d.placements {
            assert_eq!(p.origin == Origin::Vanilla, p.source == Source::Vanilla, "{}", p.id);
            if let Some(g) = &p.gate {
                assert!(d.gates.contains_key(g), "{} names the unknown gate {g}", p.id);
                assert_eq!(p.origin, Origin::Hand, "{}", p.id);
                let gate_prefix: String = format!("extra/gate/{}/", &g["extra/gate_".len()..]);
                assert!(p.id.starts_with(&gate_prefix) || p.id.starts_with("extra/hand/"), "{}", p.id);
                if p.id.starts_with(&gate_prefix) {
                    assert_eq!(p.setting.as_deref(), Some(crate::difficulty::GATES), "{}", p.id);
                }
            } else {
                assert_ne!(p.setting.as_deref(), Some(crate::difficulty::GATES), "{}", p.id);
            }
        }
        assert!(d.placements.iter().filter(|p| p.gate.is_some()).count() >= 35);
    }

    fn kept_by(keep: &str) -> Res<Data> {
        Data::parse(&one_kind("true"), &PLACE.replace("KEEP", keep), "{}")
    }

    #[test]
    fn the_embedded_placements_are_the_repo_file_with_the_whitespace_taken_out() {
        let file: &str = include_str!("../../../../data/enemy_placements.json");
        let a: J = parsed(file, PLACEMENTS_FILE).unwrap();
        let b: J = parsed(PLACEMENTS, PLACEMENTS_FILE).unwrap();
        assert!(a == b);
        println!("EMBED placements: file {} bytes, embedded {} bytes", file.len(), PLACEMENTS.len());
        let bare: usize = file.bytes().filter(|b| *b != b'\r').count();
        assert!(PLACEMENTS.len() <= bare);
        assert!(!PLACEMENTS.contains('\n'));
    }

    #[test]
    fn a_placement_that_cannot_be_swapped_needs_a_reason_and_is_found_by_its_hash() {
        let d: Data = kept_by(r#", "can_be_swapped": false, "cannot_be_swapped_reason": "W""#).unwrap();
        assert_eq!(d.keep(1), Some("W"));
        assert!(d.keep(2).is_none() && kept_by(r#", "can_be_swapped": true"#).unwrap().keep(1).is_none());
        for bad in [r#", "can_be_swapped": false"#, r#", "can_be_swapped": false, "cannot_be_swapped_reason": " ""#, r#", "can_be_swapped": "no""#, ""] {
            let e: String = kept_by(bad).unwrap_err().to_string();
            assert!(e.contains(PLACEMENTS_FILE) && e.contains("field can_be_swapped") || e.contains("field cannot_be_swapped_reason"), "{bad}: {e}");
        }
        let schema: J = parsed(include_str!("../../../../data/schemas/enemy_placements.schema.json"), "schema").unwrap();
        let p: &J = schema.get("$defs").and_then(|x| x.get("placement")).unwrap();
        assert!(p.get("properties").and_then(|x| x.get("keep")).is_none());
        assert!(texts(p.get("required").unwrap()).unwrap().iter().any(|f| f == "can_be_swapped"));
    }

    #[test]
    fn the_placements_that_cannot_be_swapped_load_with_their_reasons() {
        let d: &Data = data().unwrap();
        let kept: Vec<&Placement> = d.kept();
        let mut by: Tree<&str, usize> = Tree::new();
        for p in &kept {
            if let Some(h) = p.hash {
                assert!(d.keep(h).is_some(), "{}", p.id);
            } else {
                assert_eq!(p.source, Source::Extra, "{}", p.id);
            }
            *by.entry(p.cannot_be_swapped_reason.as_deref().unwrap()).or_insert(0) += 1;
        }
        let ordinary: usize = d.placements.iter().filter(|p| p.scope == Scope::Enemy && p.can_be_swapped).count();
        println!("CANNOT BE SWAPPED {} placements: {by:?}, {ordinary} ordinary ones can be", kept.len());
        assert!(d.placements.iter().all(|p| p.can_be_swapped == p.cannot_be_swapped_reason.is_none()));
    }

    #[test]
    fn every_placeable_kind_gives_the_two_reads_a_safe_kill_room_node_takes() {
        let d: &Data = data().unwrap();
        let bag: Vec<&Kind> = d.placeable();
        for k in &bag {
            let o: &[String] = k.outputs.as_deref().unwrap_or(&[]);
            for r in ["Dead", "Logic_Alive"] {
                assert!(o.iter().any(|x| x == r), "{} lacks {r}: {o:?}", k.id);
            }
        }
        println!("{} placeable kinds give Dead and Logic_Alive", bag.len());
        assert!(!bag.is_empty());
    }

    #[test]
    fn every_kind_carries_the_eleven_dies_by_fields_as_true_false_or_null() {
        const WAYS: [&str; 11] = ["sword", "bomb", "boomerang", "stick", "slingshot", "hammer", "dins_fire", "hookshot", "shield", "bow", "fire_arrows"];
        let raw: J = parsed(KINDS, KINDS_FILE).unwrap();
        let all: &[(String, J)] = entries(&raw, KINDS_FILE).unwrap();
        assert_eq!(all.len(), 371);
        for (id, k) in all {
            for w in WAYS {
                let v: &J = k.get(&format!("dies_by_{w}")).unwrap_or_else(|| panic!("{id} lacks dies_by_{w}"));
                assert!(matches!(v, J::Null) || v.as_bool().is_some(), "{id} dies_by_{w} is not true, false or null");
            }
            let extra: usize = k.as_obj().unwrap().iter().filter(|(n, _)| n.starts_with("dies_by_") && n.as_str() != "dies_by_combo").count();
            assert_eq!(extra, WAYS.len(), "{id} has a dies_by field outside the eleven");
        }
        let d: &Data = data().unwrap();
        let keese: Dies = d.kinds["Enemy_Keese"].dies_by;
        assert_eq!((keese.bomb, keese.sword), (Some(false), Some(true)));
        let known: usize = d.kinds.values().filter(|k| k.dies_by.sword.is_some()).count();
        println!("{known} kinds know whether a sword kills them");
        assert!(known > 0);
        assert_eq!(d.kinds["Enemy_MiddleBoss_Poe_Meg"].dies_by_combo, vec![["slingshot", "sword"], ["boomerang", "sword"]]);
        assert!(d.kinds["Enemy_Wolfos"].dies_by_combo.is_empty());
        assert!(combos(&js::parse("[[\"sword\", \"nuts\"]]").unwrap()).is_none() && combos(&js::parse("[[\"sword\", \"sword\"]]").unwrap()).is_none());
    }

    fn is_type(v: &J, t: &str) -> bool {
        match (t, v) {
            ("object", J::Obj(_)) | ("array", J::Arr(_)) | ("string", J::Str(_)) | ("boolean", J::Bool(_)) | ("null", J::Null) => true,
            ("number", J::Int(_) | J::Num(_)) => true,
            ("integer", J::Int(_)) => true,
            _ => false,
        }
    }

    fn val_num(v: &J) -> Option<f64> {
        match v {
            J::Int(n) => Some(*n as f64),
            J::Num(n) => Some(*n),
            _ => None,
        }
    }

    fn validate_schema(v: &J, s: &J, root: &J, at: &str, out: &mut Vec<String>) {
        if let Some(r) = s.get("$ref").and_then(J::as_str) {
            let mut t: &J = root;
            for part in r.trim_start_matches("#/").split('/') {
                t = t.get(part).unwrap_or_else(|| panic!("bad $ref {r}"));
            }
            validate_schema(v, t, root, at, out);
        }
        if let Some(ts) = s.get("type") {
            let ok: bool = match ts {
                J::Str(t) => is_type(v, t),
                J::Arr(xs) => xs.iter().filter_map(J::as_str).any(|t| is_type(v, t)),
                _ => false,
            };
            if !ok {
                out.push(format!("{at}: wrong type"));
                return;
            }
        }
        if let Some(J::Arr(es)) = s.get("enum")
            && !es.contains(v)
        {
            out.push(format!("{at}: not in enum"));
        }
        if let Some(c) = s.get("const")
            && v != c
        {
            out.push(format!("{at}: does not match const"));
        }
        if let J::Str(st) = v
            && let Some(n) = s.get("minLength").and_then(J::as_i64)
            && (st.chars().count() as i64) < n
        {
            out.push(format!("{at}: shorter than minLength {n}"));
        }
        if let Some(n) = val_num(v) {
            if let Some(m) = s.get("minimum").and_then(val_num)
                && n < m
            {
                out.push(format!("{at}: {n} < minimum {m}"));
            }
            if let Some(m) = s.get("maximum").and_then(val_num)
                && n > m
            {
                out.push(format!("{at}: {n} > maximum {m}"));
            }
            if let Some(m) = s.get("exclusiveMinimum").and_then(val_num)
                && n <= m
            {
                out.push(format!("{at}: {n} <= exclusiveMinimum {m}"));
            }
        }
        if let J::Arr(xs) = v {
            if let Some(m) = s.get("minItems").and_then(J::as_i64)
                && (xs.len() as i64) < m
            {
                out.push(format!("{at}: len {} < minItems {m}", xs.len()));
            }
            if let Some(m) = s.get("maxItems").and_then(J::as_i64)
                && (xs.len() as i64) > m
            {
                out.push(format!("{at}: len {} > maxItems {m}", xs.len()));
            }
            if s.get("uniqueItems").and_then(J::as_bool) == Some(true) {
                for i in 0..xs.len() {
                    if xs[i + 1..].contains(&xs[i]) {
                        out.push(format!("{at}: duplicate item at {i}"));
                    }
                }
            }
            if let Some(it) = s.get("items") {
                for (i, x) in xs.iter().enumerate() {
                    validate_schema(x, it, root, &format!("{at}/{i}"), out);
                }
            }
        }
        if let J::Obj(fs) = v {
            if let Some(J::Arr(req)) = s.get("required") {
                for r in req.iter().filter_map(J::as_str) {
                    if v.get(r).is_none() {
                        out.push(format!("{at}: missing required field {r}"));
                    }
                }
            }
            let props: Option<&J> = s.get("properties");
            let extra: Option<&J> = s.get("additionalProperties");
            for (k, x) in fs {
                if let Some(p) = props.and_then(|ps| ps.get(k)) {
                    validate_schema(x, p, root, &format!("{at}/{k}"), out);
                } else if matches!(extra, Some(J::Bool(false))) {
                    out.push(format!("{at}: unexpected field {k}"));
                } else if let Some(es) = extra.filter(|e| matches!(e, J::Obj(_))) {
                    validate_schema(x, es, root, &format!("{at}/{k}"), out);
                }
            }
        }
        if let Some(J::Arr(subs)) = s.get("allOf") {
            for sub in subs {
                validate_schema(v, sub, root, at, out);
            }
        }
        if let Some(cond) = s.get("if") {
            let mut probe: Vec<String> = Vec::new();
            validate_schema(v, cond, root, at, &mut probe);
            if probe.is_empty()
                && let Some(then) = s.get("then")
            {
                validate_schema(v, then, root, at, out);
            }
        }
    }

    #[test]
    fn all_data_files_with_schemas_match_their_json_schemas() {
        let root: std::path::PathBuf = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let dir: std::path::PathBuf = root.join("schemas");
        let mut schemas: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.ends_with(".schema.json")))
            .collect();
        schemas.sort();
        assert!(!schemas.is_empty(), "no schema files in {}", dir.display());
        let mut checked: usize = 0;
        for sp in schemas {
            let fname: &str = sp.file_name().unwrap().to_str().unwrap();
            let stem: &str = fname.strip_suffix(".schema.json").unwrap();
            let schema_raw: String = std::fs::read_to_string(&sp).unwrap();
            let schema: J = parsed(&schema_raw, fname).unwrap();
            let dp: std::path::PathBuf = root.join(format!("{stem}.json"));
            let sub: std::path::PathBuf = root.join(stem);
            let mut targets: Vec<std::path::PathBuf> = Vec::new();
            if dp.exists() {
                targets.push(dp);
            } else if sub.is_dir() {
                let mut xs: Vec<std::path::PathBuf> = std::fs::read_dir(&sub)
                    .unwrap()
                    .map(|e| e.unwrap().path())
                    .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("json"))
                    .collect();
                xs.sort();
                targets.extend(xs);
            }
            for tp in targets {
                let label: String = tp.strip_prefix(&root).unwrap_or(&tp).to_string_lossy().to_string();
                let raw: String = std::fs::read_to_string(&tp).unwrap();
                let doc: J = parsed(&raw, &label).unwrap();
                let mut errs: Vec<String> = Vec::new();
                validate_schema(&doc, &schema, &schema, &label, &mut errs);
                assert!(errs.is_empty(), "{label}: {} schema errors, first 20: {:#?}", errs.len(), &errs[..errs.len().min(20)]);
                checked += 1;
            }
        }
        assert!(checked >= 17, "expected at least 17 schema-checked data files, got {checked}");
    }

    #[test]
    fn the_insanity_fields_parse_when_present_and_are_none_when_absent_or_null() {
        let bare: Data = kept_by(r#", "can_be_swapped": true"#).unwrap();
        let p: &Placement = &bare.placements[0];
        assert_eq!((p.region.as_ref(), p.item_spot, p.requires.as_ref()), (None, None, None));
        let nulls: Data = kept_by(r#", "can_be_swapped": true, "region": null, "item_spot": null, "requires": null"#).unwrap();
        let p: &Placement = &nulls.placements[0];
        assert_eq!((p.region.as_ref(), p.item_spot, p.requires.as_ref()), (None, None, None));
        let set: Data = kept_by(r#", "can_be_swapped": true, "region": "R", "item_spot": {"pos": [1, 2.5, -3]}, "requires": "can_use(Lens_of_Truth)""#).unwrap();
        let p: &Placement = &set.placements[0];
        assert_eq!((p.region.as_deref(), p.item_spot, p.requires.as_deref()), (Some("R"), Some([1.0, 2.5, -3.0]), Some("can_use(Lens_of_Truth)")));
        for bad in [r#", "region": 3"#, r#", "item_spot": {"pos": [1, 2]}"#, r#", "item_spot": [1, 2, 3]"#, r#", "requires": true"#] {
            assert!(kept_by(&format!(r#", "can_be_swapped": true{bad}"#)).is_err(), "{bad}");
        }
        let k: Kind = Data::parse(&one_kind("true"), "[]", "{}").unwrap().kind("Enemy_K").unwrap().clone();
        assert_eq!((k.holds_item, k.dies), (None, None));
        let with = |f: &str| -> Res<Data> { Data::parse(&one_kind("true").replace(r#""enters_voids": null"#, &format!(r#""enters_voids": null, {f}"#)), "[]", "{}") };
        let k: Kind = with(r#""holds_item": true, "dies": "respawns_on_load""#).unwrap().kind("Enemy_K").unwrap().clone();
        assert_eq!((k.holds_item, k.dies), (Some(true), Some(Death::RespawnsOnLoad)));
        let k: Kind = with(r#""holds_item": null, "dies": null"#).unwrap().kind("Enemy_K").unwrap().clone();
        assert_eq!((k.holds_item, k.dies), (None, None));
        for bad in [r#""dies": "twice""#, r#""holds_item": "yes""#] {
            assert!(with(bad).is_err(), "{bad}");
        }
        for (n, d) in DEATHS {
            let k: Kind = with(&format!(r#""dies": "{n}""#)).unwrap().kind("Enemy_K").unwrap().clone();
            assert_eq!(k.dies, Some(*d));
        }
        let schema: J = parsed(include_str!("../../../../data/schemas/enemy_kinds.schema.json"), "schema").unwrap();
        let en: &J = schema.get("$defs").and_then(|x| x.get("kind")).and_then(|x| x.get("properties")).and_then(|x| x.get("dies")).and_then(|x| x.get("enum")).unwrap();
        let names: Vec<String> = en.as_arr().unwrap().iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect();
        assert_eq!(names, DEATHS.iter().map(|d| d.0.to_string()).collect::<Vec<String>>());
    }

    #[test]
    fn all_ten_extra_fills_decompress_and_parse_valid_placements() {
        let d: &Data = data().unwrap();
        assert_eq!(extra_fill_count(), 10);
        assert!(extra_fill(extra_fill_count()).is_err());
        for i in 0..extra_fill_count() {
            let ps: Vec<Placement> = extra_fill(i).unwrap();
            assert!(ps.len() > 4000, "fill {i}: {}", ps.len());
            for p in &ps {
                assert!(d.kinds.contains_key(&p.kind), "fill {i} {}: unknown kind {}", p.id, p.kind);
                assert_eq!(p.origin, Origin::Generated, "fill {i} {}", p.id);
                assert_eq!(p.source, Source::Extra, "fill {i} {}", p.id);
                let s: &Spot = p.spot.as_ref().unwrap();
                assert!(!s.offers.is_empty(), "fill {i} {}", p.id);
                assert!(s.offers.iter().all(|o| ANCHORS.iter().any(|(_, a)| *a == o.anchor)), "fill {i} {}", p.id);
            }
        }
    }

    #[test]
    fn extra_gate_watches_match_barrier_guard_kind() {
        let d: &Data = data().unwrap();
        let mut checked: usize = 0;
        for (id, g) in &d.gates {
            if !id.starts_with("extra/gate_") {
                continue;
            }
            let (guard, more): (Option<&str>, Option<&str>) = match (&g.barrier, crate::enemy_rando::gate_lock::pick(d, g)) {
                (Some(b), _) => (b.guard_kind.as_deref(), b.more_kind.as_deref()),
                (None, Some(l)) => (l.guard_kind.as_deref(), l.more_kind.as_deref()),
                (None, None) => panic!("{id} has neither a barrier nor a lock"),
            };
            checked += 1;
            match guard {
                Some(gk) => {
                    for (j, w) in g.watches.iter().enumerate() {
                        if !w.placement.starts_with("extra/gate/") {
                            continue;
                        }
                        let want: &str = if j == 0 { gk } else { more.unwrap_or(gk) };
                        let p: &Placement = d.placement(&w.placement).unwrap();
                        assert_eq!(p.kind, want, "{id} watch {j} ({})", w.placement);
                    }
                }
                None => {
                    for w in &g.watches {
                        assert!(!w.placement.starts_with("extra/gate/"), "{id} has guard_kind null but watches synthetic {}", w.placement);
                    }
                }
            }
        }
        assert!(checked >= 20, "{checked}");
    }

    #[test]
    fn extra_fill_water_offers_set_water_near_and_refuse_water_entering_kinds() {
        let d: &Data = data().unwrap();
        let dl: &Kind = d.kind("Enemy_C_DarkLink").unwrap();
        assert_eq!(dl.enters_water, Some(true));
        let ps: Vec<Placement> = extra_fill(0).unwrap();
        let mut wet_rows: usize = 0;
        let mut dry_rows: usize = 0;
        let mut floor_and_water: usize = 0;
        for p in &ps {
            let s: &Spot = p.spot.as_ref().unwrap();
            let has_water: bool = s.offers.iter().any(|o| matches!(o.anchor, Anchor::WaterSurface | Anchor::Underwater));
            assert_eq!(s.water_near, Some(has_water), "{}", p.id);
            if has_water {
                wet_rows += 1;
                assert!(fit_why(dl, Some(s), 1.0).is_err(), "{}", p.id);
                if s.offers.iter().any(|o| o.anchor == Anchor::Floor) {
                    floor_and_water += 1;
                }
            } else {
                dry_rows += 1;
            }
        }
        assert!(wet_rows > 100 && dry_rows > 100, "wet={wet_rows} dry={dry_rows}");
        if floor_and_water == 0 {
            let mut s: Spot = ps.iter().find(|p| p.spot.as_ref().unwrap().water_near == Some(true)).unwrap().spot.clone().unwrap();
            s.offers.push(Offer { anchor: Anchor::Floor, space: Space { clear_radius: Some(3.0), headroom: Some(4.0) } });
            assert_eq!(fit_why(dl, Some(&s), 1.0), Err(W::FitWater));
        }
    }

    #[test]
    fn kind_type_parses_all_values_and_rejects_unknown() {
        for &(raw, want) in KIND_TYPES {
            let src: String = one_kind("true").replace(r#""type": "ordinary""#, &format!(r#""type": "{raw}""#));
            let parsed_d: Data = Data::parse(&src, "[]", "{}").unwrap();
            let k: &Kind = parsed_d.kind("Enemy_K").unwrap();
            assert_eq!(k.kind_type, want);
            assert_eq!(k.is_miniboss(), want == KindType::Miniboss);
        }
        let bad_src: String = one_kind("true").replace(r#""type": "ordinary""#, r#""type": "legendary""#);
        let err: String = Data::parse(&bad_src, "[]", "{}").unwrap_err().to_string();
        assert!(err.contains("type"), "{err}");
        let d: &Data = data().unwrap();
        assert!(d.kind("Enemy_DeadHand").unwrap().is_miniboss());
        assert!(d.kind("Enemy_C_DarkLink").unwrap().is_miniboss());
        assert!(d.kind("Enemy_Stalfos_Weak").unwrap().is_miniboss());
        assert!(d.kind("Enemy_IronKnuckle_Silver").unwrap().is_miniboss());
        assert!(d.kind("Enemy_MiddleBoss_FlareDancer").unwrap().is_miniboss());
        assert!(d.kind("Enemy_Wolfos_White").unwrap().is_miniboss());
        assert!(!d.kind("Enemy_Keese").unwrap().is_miniboss());
        assert_eq!(d.kind("Enemy_Keese").unwrap().kind_type, KindType::Ordinary);
    }

    #[test]
    fn alt_spot_keeps_fliers_at_primary_and_relocates_ground_kinds() {
        let d: &Data = data().unwrap();
        let poe: &Kind = d.kind("Enemy_Poe").unwrap();
        let stalfos: &Kind = d.kind("Enemy_Stalfos").unwrap();
        let ids: [&str; 9] = [
            "ebc4852cbd574191",
            "f4abfb38bdc1276c",
            "897c76ac556e04a3",
            "f43298a43d17819e",
            "3ba733d6d8731fe5",
            "a8708b9b99fccfb9",
            "fab4f0e793dc9416",
            "135f2e6f18f389bd",
            "3041f2e03325ead3",
        ];
        for id in ids {
            let p: &Placement = d.placement(id).unwrap();
            let s: &Spot = p.spot.as_ref().unwrap();
            assert!(!s.offers.iter().any(|o| o.anchor == Anchor::Floor), "{id} still offers primary floor");
            assert!(p.alt_spot.is_some(), "{id} missing alt_spot");
            assert!(matches!(resolve_spot(poe, p, 1.0), Some(ResolvedSpot::Primary(_))), "{id} poe");
            assert!(matches!(resolve_spot(stalfos, p, 1.0), Some(ResolvedSpot::Alt(_))), "{id} stalfos");
            assert!(fits(poe, p), "{id} fits poe");
            assert!(fits(stalfos, p), "{id} fits stalfos");
            if let Some(item_pos) = p.item_spot {
                assert_eq!(item_pos, p.alt_spot.as_ref().unwrap().pos, "{id} item_spot still at hazard");
            }
        }
        let lava: [&str; 4] = ["FireTemple", "DeathMountainCrater", "GerudoTrainingGround", "InsideGanonCastle"];
        for p in d.placements.iter().filter(|p| p.kind == "Enemy_Bubble_Red" && lava.contains(&p.map.as_str())) {
            assert!(p.item_spot.is_none(), "{} lava red bubble still has item_spot", p.id);
        }
    }

    #[test]
    fn bug_botw_room3_coffin_item_spots_clear_of_enclosure() {
        let d: &Data = data().unwrap();
        let pairs: [([&str; 2], f64, f64); 2] = [
            (["b6f3d31562590b92", "c1de10fac4d9d93a"], -53.5, -21.5),
            (["5db2353b1404ca4e", "567c65bed3f241c5"], -48.1, -11.5),
        ];
        for (ids, min_x, min_z) in pairs {
            let spots: Vec<(&str, [f64; 3])> = ids.iter().map(|id| (*id, d.placement(id).unwrap().item_spot.unwrap())).collect();
            for (id, [x, y, z]) in &spots {
                assert!(
                    *x >= min_x && *z >= min_z && (99.9..=100.1).contains(y),
                    "{id} item_spot still inside coffin enclosure: [{x}, {y}, {z}]"
                );
            }
            let a: [f64; 3] = spots[0].1;
            let b: [f64; 3] = spots[1].1;
            assert!((a[0] - b[0]).hypot(a[2] - b[2]) >= 1.0, "{} and {} stack", ids[0], ids[1]);
        }
    }
}
