pub mod dynamic;

use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::fmt::Write as W;
use std::path::PathBuf as PB;
use std::sync::OnceLock as Once;

use crate::byml::{Byml, Node};
use crate::difficulty::hook;
use crate::difficulty::saved_flags;
use crate::error::{Error, Res};
use crate::json::{self as js, Json};
use crate::modpack::Pack;
use crate::pickup_pack::sizes::file_size;
use crate::qol::{edit_zs, Have};
use crate::rng::Rng;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::sarc::{self, Entry};
use crate::staging::Out;
use crate::zs;

const CONFIG_JSON: &str = include_str!("../../../../../data/darkness_config.json");

pub const PALETTES: &str = "Pack/EnvPalette.pack.zs";
pub const BGM_TABLE: &str = "Sound/Bgm/bgm.Product.111.byml.zs";
pub const BGM_GENERAL_PARAM: &str = "Sound/Bgm/Game/BGMGeneralParam/BGMGeneralParam_Default.game__sound__BGMGeneralParam.bgyml";
const BGM_AREA_PROC: &str = "Work/Sound/Bgm/Game/BgmBaseParam/AreaBgmWithFadeDelay.game__sound__BgmProcParam.gyml";
const NATIVE_AREA_BGMS: [&str; 2] = ["BGM_GanonTower", "BGM_Common_Dungeon"];
pub const RES_ENV_DIR: &str = "WorldMgr/ResEnvPalette/";
pub const RES_ENV_EXT: &str = ".game__wm__ResEnvPalette.bgyml";
pub const FALLBACK_PALETTE: &str = "WorldMgr/ResEnvPalette/FixedField_Bluesky_3_Noon.game__wm__ResEnvPalette.bgyml";
pub const PALETTE_DIRS: [&str; 3] = [
    RES_ENV_DIR,
    "WorldMgr/ResFixedEnvPalette/",
    "WorldMgr/ResEnvPaletteAreaUnique/",
];
pub const EXCLUDED_PREFIXES: [&str; 8] = [
    "Parent_",
    "Default.",
    "Dm_",
    "Demo_",
    "SageRoom",
    "EnemyMuseum",
    "BossRush",
    "FinalBattleField",
];
pub const EXPOSURE: &str = "ExposureValue";
pub const STORM: &str = "Work/WorldMgr/ResWeatherInfluenceParam/Thunderstorm.game__wm__ResWeatherInfluenceParam.gyml";
pub const WEATHER: &str = "WeatherData";
pub const WEATHER_FILE: &str = "WeatherFileName";
pub const MIN_FACTOR: f32 = 0.0;
pub const MAX_FACTOR: f32 = 16.0;
pub const MAX_DEAD_HANDS: u8 = 3;
pub const BGM_AUTO: &str = "auto";
pub const FACTOR_KEYS: [&str; 25] = [
    "bgdif",
    "skysun",
    "hemi",
    "ambient",
    "skybounce",
    "skyadhoc",
    "fogcolor",
    "fogend",
    "vfogmainlight",
    "vfog1emission",
    "vfog2emission",
    "vfog1emissioncolor",
    "vfog2emissioncolor",
    "vfog1mie",
    "vfog2mie",
    "vfog1near",
    "vfog2near",
    "vfog1far",
    "vfog2far",
    "vfogbake",
    "specular",
    "cubemap",
    "bakeexp",
    "fieldobj",
    "exposure",
];
const DEFAULT_ONE_SCALARS: [&str; 6] = [
    "DirectionalLightBounceScale",
    "SkyLightBounceScale",
    "SkyLightAdhocScale",
    "SpecularIntensity",
    "SkyCubeMapCoef",
    "VolumeFogProbeBakeLightScale",
];

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Tier {
    Super,
    Medium,
    Little,
    Normal,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HandsConfig {
    pub max_active: u32,
    pub interval_frames: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DefaultConfig {
    pub storm: bool,
    pub hands: HandsConfig,
    pub factors: BM<String, f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AreaConfig {
    pub label: String,
    pub maps: Vec<String>,
    pub palettes: Vec<String>,
    pub dead_hands: u8,
    pub cursed_by: Option<String>,
    pub storm: bool,
    pub bgm: String,
    pub hands: Option<HandsConfig>,
    pub factors: BM<String, f32>,
    pub tier_overrides: BM<String, BM<String, f32>>,
    pub palette_overrides: BM<String, BM<String, f32>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub version: i64,
    pub bgm_candidates: Vec<String>,
    pub default: DefaultConfig,
    pub areas: BM<String, AreaConfig>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MapPlan {
    pub area: String,
    pub map: String,
    pub is_host: bool,
    pub host_area: String,
    pub host_maps: Vec<String>,
    pub dead_hands: u8,
    pub storm: bool,
    pub bgm: String,
    pub hands: HandsConfig,
    pub flags: Vec<String>,
    pub palettes: BM<Tier, String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DarknessPlan {
    pub host_areas: Vec<String>,
    pub linked_areas: Vec<String>,
    pub maps: BM<String, MapPlan>,
    pub flags: Vec<String>,
}

impl DarknessPlan {
    pub fn empty() -> Self {
        Self {
            host_areas: Vec::new(),
            linked_areas: Vec::new(),
            maps: BM::new(),
            flags: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.host_areas.is_empty()
    }

    pub fn all_areas(&self) -> Vec<String> {
        let mut s: BS<String> = BS::new();
        for a in &self.host_areas {
            s.insert(a.clone());
        }
        for a in &self.linked_areas {
            s.insert(a.clone());
        }
        s.into_iter().collect()
    }
}

enum Target {
    Scalar(&'static [&'static str]),
    Rgb(&'static str),
    NestedScalar(&'static str, &'static str),
    NestedRgb(&'static str, &'static str),
}

fn bad(m: &str) -> Error {
    Error::Msg(format!("extra darkness: {m}"))
}

fn target_of(key: &str) -> Option<Target> {
    match key {
        "bgdif" => Some(Target::Scalar(&["BgDifIntensity"])),
        "skysun" => Some(Target::Scalar(&["SkySunColorIntensity"])),
        "hemi" => Some(Target::Scalar(&["HemiLightIntensity", "SubCharaLightIntensity"])),
        "ambient" => Some(Target::Scalar(&["AmbientIntensity"])),
        "skybounce" => Some(Target::Scalar(&["SkyLightBounceScale", "DirectionalLightBounceScale"])),
        "skyadhoc" => Some(Target::Scalar(&["SkyLightAdhocScale"])),
        "fogcolor" => Some(Target::Rgb("FogColor")),
        "fogend" => Some(Target::Scalar(&["FogEnd"])),
        "vfogmainlight" => Some(Target::Scalar(&[
            "VolumeFogMainLightScale",
            "VFMainLightScale",
            "VolumeFogProbeSkyLightScale",
            "VolumeFogProbeBounceLightScale",
        ])),
        "vfog1emission" => Some(Target::NestedScalar("VolumeFogParams1", "EmissionDensity")),
        "vfog2emission" => Some(Target::NestedScalar("VolumeFogParams2", "EmissionDensity")),
        "vfog1emissioncolor" => Some(Target::NestedRgb("VolumeFogParams1", "EmissionColor")),
        "vfog2emissioncolor" => Some(Target::NestedRgb("VolumeFogParams2", "EmissionColor")),
        "vfog1mie" => Some(Target::NestedScalar("VolumeFogParams1", "MieDensity")),
        "vfog2mie" => Some(Target::NestedScalar("VolumeFogParams2", "MieDensity")),
        "vfog1near" => Some(Target::NestedScalar("VolumeFogParams1", "NearDensity")),
        "vfog2near" => Some(Target::NestedScalar("VolumeFogParams2", "NearDensity")),
        "vfog1far" => Some(Target::NestedScalar("VolumeFogParams1", "FarDensity")),
        "vfog2far" => Some(Target::NestedScalar("VolumeFogParams2", "FarDensity")),
        "vfogbake" => Some(Target::Scalar(&["VolumeFogProbeBakeLightScale"])),
        "specular" => Some(Target::Scalar(&[
            "SpecularIntensity",
            "AddSpecLightIntensity",
            "SkyCubeMapCoef",
            "CausticsReflectionIntensity",
        ])),
        "cubemap" => Some(Target::Rgb("CubeMapAmbientColor")),
        "bakeexp" => Some(Target::Scalar(&["ExposureBakeLightMaxLuminance", "ExposureBakeLightMinLuminance"])),
        "fieldobj" => Some(Target::Scalar(&["FieldObjCharaLightIntensity"])),
        "exposure" => Some(Target::Scalar(&[EXPOSURE])),
        _ => None,
    }
}

fn parse_factor(k: &str, v: &Json) -> Res<f32> {
    if !FACTOR_KEYS.contains(&k) {
        return Err(bad(&format!("unknown factor key {k}")));
    }
    let n: f64 = match v {
        Json::Int(x) => *x as f64,
        Json::Num(x) => *x,
        _ => return Err(bad(&format!("factor {k} must be a number"))),
    };
    if !n.is_finite() || n < MIN_FACTOR as f64 || n > MAX_FACTOR as f64 {
        return Err(bad(&format!("factor {k} value {n} is outside {MIN_FACTOR} to {MAX_FACTOR}")));
    }
    Ok(n as f32)
}

fn parse_factors(j: &Json) -> Res<BM<String, f32>> {
    let pairs: &[(String, Json)] = j.as_obj().ok_or_else(|| bad("factors must be an object"))?;
    let mut out: BM<String, f32> = BM::new();
    for (k, v) in pairs {
        out.insert(k.clone(), parse_factor(k, v)?);
    }
    Ok(out)
}

fn parse_str_list(j: &Json, field: &str) -> Res<Vec<String>> {
    let arr: &[Json] = j.as_arr().ok_or_else(|| bad(&format!("{field} must be an array")))?;
    let mut out: Vec<String> = Vec::with_capacity(arr.len());
    for x in arr {
        let s: &str = x.as_str().ok_or_else(|| bad(&format!("{field} entries must be strings")))?;
        if s.trim().is_empty() {
            return Err(bad(&format!("{field} entries must not be empty")));
        }
        out.push(s.to_string());
    }
    Ok(out)
}

fn parse_hands(j: &Json, field: &str) -> Res<HandsConfig> {
    if j.as_obj().is_none() {
        return Err(bad(&format!("{field} must be an object")));
    }
    let raw_max: i64 = j
        .get("max_active")
        .and_then(Json::as_i64)
        .ok_or_else(|| bad(&format!("{field}.max_active must be an integer")))?;
    let max_active: u32 = u32::try_from(raw_max)
        .map_err(|_| bad(&format!("{field}.max_active must be non-negative")))?;
    let raw_int: i64 = j
        .get("interval_frames")
        .and_then(Json::as_i64)
        .ok_or_else(|| bad(&format!("{field}.interval_frames must be an integer")))?;
    if raw_int <= 0 {
        return Err(bad(&format!("{field}.interval_frames must be positive")));
    }
    let interval_frames: u32 = u32::try_from(raw_int)
        .map_err(|_| bad(&format!("{field}.interval_frames is out of range")))?;
    Ok(HandsConfig { max_active, interval_frames })
}

fn parse_tier_overrides(j: &Json, area_key: &str) -> Res<BM<String, BM<String, f32>>> {
    let pairs: &[(String, Json)] = j
        .as_obj()
        .ok_or_else(|| bad(&format!("areas.{area_key}.tier_overrides must be an object")))?;
    let mut out: BM<String, BM<String, f32>> = BM::new();
    for (k, v) in pairs {
        if !matches!(k.as_str(), "medium" | "little") {
            return Err(bad(&format!("areas.{area_key}.tier_overrides has invalid tier {k}")));
        }
        out.insert(k.clone(), parse_factors(v)?);
    }
    Ok(out)
}

pub fn parse_config(raw: &str) -> Res<Config> {
    let root: Json = js::parse(raw)?;
    let version: i64 = root.get("version").and_then(Json::as_i64).ok_or_else(|| bad("missing version"))?;
    if version != 2 {
        return Err(bad(&format!("unsupported version {version}")));
    }
    let bgm_candidates: Vec<String> = match root.get("bgm_candidates") {
        Some(v) => parse_str_list(v, "bgm_candidates")?,
        None => return Err(bad("missing bgm_candidates")),
    };
    if bgm_candidates.is_empty() {
        return Err(bad("bgm_candidates must not be empty"));
    }
    let def_j: &Json = root.get("default").ok_or_else(|| bad("missing default"))?;
    let def_storm: bool = def_j.get("storm").and_then(Json::as_bool).unwrap_or(false);
    let def_hands: HandsConfig = match def_j.get("hands") {
        Some(h) => parse_hands(h, "default.hands")?,
        None => HandsConfig { max_active: 3, interval_frames: 300 },
    };
    let def_factors: BM<String, f32> = match def_j.get("factors") {
        Some(f) => parse_factors(f)?,
        None => BM::new(),
    };
    let areas_pairs: &[(String, Json)] = root.get("areas").and_then(Json::as_obj).ok_or_else(|| bad("missing areas"))?;
    if areas_pairs.is_empty() {
        return Err(bad("areas must not be empty"));
    }
    let mut areas: BM<String, AreaConfig> = BM::new();
    for (k, v) in areas_pairs {
        let label: String = v.get("label").and_then(Json::as_str).unwrap_or(k.as_str()).to_string();
        let maps: Vec<String> = match v.get("maps") {
            Some(m) => parse_str_list(m, "maps")?,
            None => Vec::new(),
        };
        let palettes: Vec<String> = match v.get("palettes") {
            Some(p) => parse_str_list(p, "palettes")?,
            None => Vec::new(),
        };
        let cursed_by: Option<String> = match v.get("cursed_by") {
            None | Some(Json::Null) => None,
            Some(cb) => {
                let s: &str = cb
                    .as_str()
                    .ok_or_else(|| bad(&format!("areas.{k}.cursed_by must be a string")))?;
                if s.trim().is_empty() {
                    return Err(bad(&format!("areas.{k}.cursed_by must not be empty")));
                }
                Some(s.to_string())
            }
        };
        let raw_dh: i64 = match v.get("dead_hands") {
            Some(d) => d
                .as_i64()
                .ok_or_else(|| bad(&format!("areas.{k}.dead_hands must be an integer")))?,
            None => {
                if cursed_by.is_some() { 0 } else { 1 }
            }
        };
        if !(0..=MAX_DEAD_HANDS as i64).contains(&raw_dh) {
            return Err(bad(&format!("areas.{k}.dead_hands value {raw_dh} is outside 0 to {MAX_DEAD_HANDS}")));
        }
        let dead_hands: u8 = raw_dh as u8;
        if cursed_by.is_some() && dead_hands != 0 {
            return Err(bad(&format!("areas.{k} has cursed_by and non-zero dead_hands")));
        }
        if cursed_by.is_none() && dead_hands == 0 {
            return Err(bad(&format!("areas.{k} has dead_hands 0 without cursed_by")));
        }
        let storm: bool = v.get("storm").and_then(Json::as_bool).unwrap_or(def_storm);
        let bgm: String = match v.get("bgm") {
            None | Some(Json::Null) => BGM_AUTO.to_string(),
            Some(b) => {
                let s: &str = b
                    .as_str()
                    .ok_or_else(|| bad(&format!("areas.{k}.bgm must be a string")))?;
                if s != BGM_AUTO && !bgm_candidates.iter().any(|c| c == s) {
                    return Err(bad(&format!("areas.{k}.bgm value {s} is not auto or in bgm_candidates")));
                }
                s.to_string()
            }
        };
        let hands: Option<HandsConfig> = match v.get("hands") {
            None | Some(Json::Null) => None,
            Some(h) => Some(parse_hands(h, &format!("areas.{k}.hands"))?),
        };
        let factors: BM<String, f32> = match v.get("factors") {
            Some(f) => parse_factors(f)?,
            None => BM::new(),
        };
        let tier_overrides: BM<String, BM<String, f32>> = match v.get("tier_overrides") {
            Some(tov) => parse_tier_overrides(tov, k)?,
            None => BM::new(),
        };
        let mut palette_overrides: BM<String, BM<String, f32>> = BM::new();
        if let Some(ov) = v.get("palette_overrides") {
            let ov_pairs: &[(String, Json)] = ov.as_obj().ok_or_else(|| bad("palette_overrides must be an object"))?;
            for (pk, pv) in ov_pairs {
                palette_overrides.insert(pk.clone(), parse_factors(pv)?);
            }
        }
        areas.insert(
            k.clone(),
            AreaConfig {
                label,
                maps,
                palettes,
                dead_hands,
                cursed_by,
                storm,
                bgm,
                hands,
                factors,
                tier_overrides,
                palette_overrides,
            },
        );
    }
    for (k, a) in &areas {
        if let Some(host_key) = &a.cursed_by {
            if host_key == k {
                return Err(bad(&format!("areas.{k}.cursed_by cannot point to itself")));
            }
            let Some(host) = areas.get(host_key) else {
                return Err(bad(&format!("areas.{k}.cursed_by points to unknown area {host_key}")));
            };
            if host.dead_hands == 0 || host.cursed_by.is_some() {
                return Err(bad(&format!("areas.{k}.cursed_by must point to a host area with dead_hands >= 1")));
            }
        }
    }
    Ok(Config {
        version,
        bgm_candidates,
        default: DefaultConfig { storm: def_storm, hands: def_hands, factors: def_factors },
        areas,
    })
}

pub fn config() -> Res<&'static Config> {
    static CFG: Once<Result<Config, String>> = Once::new();
    match CFG.get_or_init(|| parse_config(CONFIG_JSON).map_err(|e| e.to_string())) {
        Ok(c) => Ok(c),
        Err(e) => Err(Error::Msg(e.clone())),
    }
}

fn tier_step(key: &str, tier: Tier) -> f32 {
    let direct_sun: bool = matches!(key, "bgdif" | "skysun");
    let fog_shape: bool = matches!(
        key,
        "fogend" | "vfog1near" | "vfog2near" | "vfog1far" | "vfog2far" | "vfog1mie" | "vfog2mie"
    );
    match tier {
        Tier::Super => 0.0,
        Tier::Medium => {
            if direct_sun {
                0.0
            } else if key == "exposure" {
                0.50
            } else if fog_shape {
                0.55
            } else {
                0.15
            }
        }
        Tier::Little => {
            if direct_sun {
                0.02
            } else if key == "exposure" {
                0.75
            } else if fog_shape {
                0.80
            } else {
                0.40
            }
        }
        Tier::Normal => 1.0,
    }
}

pub fn tier_factors(area: &AreaConfig, def: &DefaultConfig, tier: Tier) -> BM<String, f32> {
    if tier == Tier::Normal {
        return BM::new();
    }
    let mut base: BM<String, f32> = def.factors.clone();
    for (k, v) in &area.factors {
        base.insert(k.clone(), *v);
    }
    let mut out: BM<String, f32> = BM::new();
    for (k, s) in &base {
        let step: f32 = tier_step(k, tier);
        let v: f32 = if step == 0.0 {
            *s
        } else {
            *s + step * (1.0 - *s)
        };
        out.insert(k.clone(), v);
    }
    let ov_key: Option<&str> = match tier {
        Tier::Medium => Some("medium"),
        Tier::Little => Some("little"),
        Tier::Super | Tier::Normal => None,
    };
    if let Some(ok) = ov_key
        && let Some(ov) = area.tier_overrides.get(ok)
    {
        for (k, v) in ov {
            out.insert(k.clone(), *v);
        }
    }
    out
}

pub fn flag_name(map: &str, idx: u8) -> String {
    format!("Ootrr_Darkness_{map}_{idx}")
}

pub fn palette_name(map: &str, tier: Tier) -> Option<String> {
    match tier {
        Tier::Super => Some(format!("OotrrDark_{map}_Super")),
        Tier::Medium => Some(format!("OotrrDark_{map}_Med")),
        Tier::Little => Some(format!("OotrrDark_{map}_Little")),
        Tier::Normal => None,
    }
}

pub fn palette_entry_path(name: &str) -> String {
    format!("{RES_ENV_DIR}{name}{RES_ENV_EXT}")
}

fn map_palettes(map: &str, dead_hands: u8) -> BM<Tier, String> {
    let mut out: BM<Tier, String> = BM::new();
    if dead_hands >= 1
        && let Some(p) = palette_name(map, Tier::Super)
    {
        out.insert(Tier::Super, p);
    }
    if dead_hands >= 2
        && let Some(p) = palette_name(map, Tier::Medium)
    {
        out.insert(Tier::Medium, p);
    }
    if dead_hands >= 3
        && let Some(p) = palette_name(map, Tier::Little)
    {
        out.insert(Tier::Little, p);
    }
    out
}

fn pick_bgm(seed: &str, map: &str, area: &AreaConfig, cfg: &Config) -> String {
    if area.bgm != BGM_AUTO {
        return area.bgm.clone();
    }
    if cfg.bgm_candidates.is_empty() {
        return String::new();
    }
    let mut r: Rng = Rng::from_text(&format!("{seed} extra_darkness bgm {map}"));
    let idx: usize = r.below(cfg.bgm_candidates.len() as u64) as usize;
    cfg.bgm_candidates[idx].clone()
}

fn match_host_maps(linked_map: &str, host_maps: &[String]) -> Vec<String> {
    let suffix: Option<&str> = if linked_map.ends_with("_Child") || linked_map == "HyruleCastle" {
        Some("_Child")
    } else if linked_map.ends_with("_Adult") {
        Some("_Adult")
    } else {
        None
    };
    if let Some(sfx) = suffix {
        let matched: Vec<String> = host_maps.iter().filter(|m| m.ends_with(sfx)).cloned().collect();
        if !matched.is_empty() {
            return matched;
        }
    }
    host_maps.to_vec()
}

pub fn area_count(level: i64, total: usize) -> usize {
    if level <= 0 || total == 0 {
        return 0;
    }
    if level >= 10 {
        return total;
    }
    ((total * level as usize) + 5) / 10
}

pub fn select_areas(seed: &str, level: i64, cfg: &Config) -> Vec<String> {
    let mut keys: Vec<String> = cfg
        .areas
        .iter()
        .filter(|(_, a)| a.dead_hands >= 1)
        .map(|(k, _)| k.clone())
        .collect();
    let n: usize = area_count(level, keys.len());
    if n == 0 {
        return Vec::new();
    }
    if n >= keys.len() {
        return keys;
    }
    let mut r: Rng = Rng::from_text(&format!("{seed} extra_darkness"));
    r.shuffle(&mut keys);
    keys.truncate(n);
    keys.sort();
    keys
}

pub fn plan(seed: &str, level: i64, cfg: &Config) -> DarknessPlan {
    if level <= 0 {
        return DarknessPlan::empty();
    }
    let host_areas: Vec<String> = select_areas(seed, level, cfg);
    if host_areas.is_empty() {
        return DarknessPlan::empty();
    }
    let host_set: BS<&str> = host_areas.iter().map(String::as_str).collect();
    let mut maps: BM<String, MapPlan> = BM::new();
    let mut all_flags: BS<String> = BS::new();
    for ak in &host_areas {
        let Some(area) = cfg.areas.get(ak) else {
            continue;
        };
        let hands: HandsConfig = area.hands.clone().unwrap_or_else(|| cfg.default.hands.clone());
        for m in &area.maps {
            let mut m_flags: Vec<String> = Vec::with_capacity(area.dead_hands as usize);
            for i in 0..area.dead_hands {
                let f: String = flag_name(m, i);
                all_flags.insert(f.clone());
                m_flags.push(f);
            }
            let bgm: String = pick_bgm(seed, m, area, cfg);
            let palettes: BM<Tier, String> = map_palettes(m, area.dead_hands);
            maps.insert(
                m.clone(),
                MapPlan {
                    area: ak.clone(),
                    map: m.clone(),
                    is_host: true,
                    host_area: ak.clone(),
                    host_maps: vec![m.clone()],
                    dead_hands: area.dead_hands,
                    storm: area.storm,
                    bgm,
                    hands: hands.clone(),
                    flags: m_flags,
                    palettes,
                },
            );
        }
    }
    let mut linked_areas: Vec<String> = Vec::new();
    for (ak, area) in &cfg.areas {
        let Some(host_key) = &area.cursed_by else {
            continue;
        };
        if !host_set.contains(host_key.as_str()) {
            continue;
        }
        let Some(host_area) = cfg.areas.get(host_key) else {
            continue;
        };
        linked_areas.push(ak.clone());
        let hands: HandsConfig = area.hands.clone().unwrap_or_else(|| cfg.default.hands.clone());
        for m in &area.maps {
            let h_maps: Vec<String> = match_host_maps(m, &host_area.maps);
            let mut m_flags: Vec<String> = Vec::new();
            for hm in &h_maps {
                for i in 0..host_area.dead_hands {
                    m_flags.push(flag_name(hm, i));
                }
            }
            let bgm: String = pick_bgm(seed, m, area, cfg);
            let palettes: BM<Tier, String> = map_palettes(m, host_area.dead_hands);
            maps.insert(
                m.clone(),
                MapPlan {
                    area: ak.clone(),
                    map: m.clone(),
                    is_host: false,
                    host_area: host_key.clone(),
                    host_maps: h_maps,
                    dead_hands: host_area.dead_hands,
                    storm: area.storm,
                    bgm,
                    hands: hands.clone(),
                    flags: m_flags,
                    palettes,
                },
            );
        }
    }
    DarknessPlan {
        host_areas,
        linked_areas,
        maps,
        flags: all_flags.into_iter().collect(),
    }
}

pub fn note(level: i64) -> String {
    let (n, total): (usize, usize) = match config() {
        Ok(cfg) => {
            let t: usize = cfg.areas.values().filter(|a| a.dead_hands >= 1).count();
            let p: DarknessPlan = plan("", level, cfg);
            (p.host_areas.len(), t)
        }
        Err(_) => (0, 0),
    };
    format!("Extra Darkness {level}/10: {n} of {total} host areas are cursed with darkness, spooky music and Dead Hand bosses.")
}

pub fn spoiler(seed: &str, level: i64) -> Res<String> {
    let cfg: &Config = config()?;
    let p: DarknessPlan = plan(seed, level, cfg);
    if p.is_empty() {
        return Ok(String::new());
    }
    let mut linked_by_host: BM<&str, Vec<&str>> = BM::new();
    for lk in &p.linked_areas {
        if let Some(la) = cfg.areas.get(lk)
            && let Some(hk) = &la.cursed_by
        {
            linked_by_host.entry(hk.as_str()).or_default().push(lk.as_str());
        }
    }
    let mut out: String = String::new();
    let _ = writeln!(
        out,
        "Extra Darkness, {} host areas cursed, {} linked safe areas",
        p.host_areas.len(),
        p.linked_areas.len()
    );
    for hk in &p.host_areas {
        let Some(a) = cfg.areas.get(hk) else {
            let _ = writeln!(out, "  {hk}");
            continue;
        };
        let mut bgms: Vec<&str> = Vec::new();
        for m in &a.maps {
            if let Some(mp) = p.maps.get(m)
                && !bgms.contains(&mp.bgm.as_str())
            {
                bgms.push(mp.bgm.as_str());
            }
        }
        let dh_noun: &str = if a.dead_hands == 1 { "Dead Hand" } else { "Dead Hands" };
        let bgm_text: String = bgms.join(" / ");
        let linked_text: String = match linked_by_host.get(hk.as_str()) {
            Some(list) if !list.is_empty() => format!(", linked: {}", list.join(", ")),
            _ => String::new(),
        };
        let _ = writeln!(
            out,
            "  {hk} ({}): {} {dh_noun}, BGM {bgm_text}{linked_text}",
            a.label, a.dead_hands
        );
    }
    Ok(out)
}

pub fn weather_file(map: &str) -> String {
    format!("WorldMgr/WorldParam/{map}.game__wm__WorldParam.bgyml")
}

pub fn area_bgm_player_name(track: &str) -> String {
    if NATIVE_AREA_BGMS.contains(&track) {
        track.to_string()
    } else {
        dynamic::bgm_actor_name(track)
    }
}

pub fn sources() -> Vec<String> {
    let mut out: BS<String> = BS::new();
    out.insert(PALETTES.to_string());
    out.insert(BGM_TABLE.to_string());
    out.insert(crate::key_log::MENU_PACK.to_string());
    for s in dynamic::sources() {
        out.insert(s);
    }
    out.into_iter().collect()
}

pub fn is_excluded(entry_name: &str) -> bool {
    let Some(stem) = PALETTE_DIRS.iter().find_map(|d| entry_name.strip_prefix(d)) else {
        return true;
    };
    EXCLUDED_PREFIXES.iter().any(|p| stem.starts_with(p))
}

fn parent_entry_name(p: &str) -> String {
    let trimmed: &str = p.strip_prefix("Work/").unwrap_or(p);
    match trimmed.strip_suffix(".gyml") {
        Some(base) => format!("{base}.bgyml"),
        None => trimmed.to_string(),
    }
}

fn resolve_field(orig: &BM<String, Byml>, name: &str, key: &str, depth: usize) -> Option<Node> {
    if depth > 16 {
        return None;
    }
    let b: &Byml = orig.get(name)?;
    if let Some(v) = b.root.get(key) {
        return Some(v.clone());
    }
    let p: &str = b.root.get("$parent").and_then(Node::as_str)?;
    let pname: String = parent_entry_name(p);
    resolve_field(orig, &pname, key, depth + 1)
}

fn resolve_nested(orig: &BM<String, Byml>, name: &str, parent_key: &str, sub_key: &str, depth: usize) -> Option<Node> {
    if depth > 16 {
        return None;
    }
    let b: &Byml = orig.get(name)?;
    if let Some(v) = b.root.get(parent_key).and_then(|n| n.get(sub_key)) {
        return Some(v.clone());
    }
    let p: &str = b.root.get("$parent").and_then(Node::as_str)?;
    let pname: String = parent_entry_name(p);
    resolve_nested(orig, &pname, parent_key, sub_key, depth + 1)
}

fn scale_f32(n: &Node, f: f32) -> Option<Node> {
    match n {
        Node::F32(v) => Some(Node::F32(*v * f)),
        _ => None,
    }
}

fn scale_rgb(n: &Node, f: f32) -> Option<Node> {
    let Node::Map(m) = n else {
        return None;
    };
    let mut out: Vec<(String, Node)> = Vec::with_capacity(m.len());
    let mut hit: bool = false;
    for (k, v) in m {
        if matches!(k.as_str(), "R" | "G" | "B")
            && let Node::F32(x) = v
        {
            out.push((k.clone(), Node::F32(*x * f)));
            hit = true;
        } else {
            out.push((k.clone(), v.clone()));
        }
    }
    if hit { Some(Node::Map(out)) } else { None }
}

fn set_nested(orig: &BM<String, Byml>, name: &str, target: &mut Byml, pk: &str, sk: &str, val: Node) -> bool {
    if target.root.get(pk).is_none() {
        let base: Node = resolve_field(orig, name, pk, 0).unwrap_or_else(|| Node::Map(Vec::new()));
        target.root.set(pk, base);
    }
    match target.root.get_mut(pk) {
        Some(sub) => sub.set(sk, val),
        None => false,
    }
}

fn apply_factors(orig: &BM<String, Byml>, name: &str, target: &mut Byml, factors: &BM<String, f32>) -> usize {
    let mut n: usize = 0;
    for (fk, fv) in factors {
        if (*fv - 1.0).abs() < 1e-6 {
            continue;
        }
        let Some(t) = target_of(fk) else {
            continue;
        };
        match t {
            Target::Scalar(keys) => {
                for k in keys {
                    if let Some(base) = resolve_field(orig, name, k, 0) {
                        if let Some(scaled) = scale_f32(&base, *fv) {
                            target.root.set(k, scaled);
                            n += 1;
                        }
                    } else if DEFAULT_ONE_SCALARS.contains(k) {
                        target.root.set(k, Node::F32(*fv));
                        n += 1;
                    }
                }
            }
            Target::Rgb(k) => {
                if let Some(base) = resolve_field(orig, name, k, 0)
                    && let Some(scaled) = scale_rgb(&base, *fv)
                {
                    target.root.set(k, scaled);
                    n += 1;
                }
            }
            Target::NestedScalar(pk, sk) => {
                if let Some(base) = resolve_nested(orig, name, pk, sk, 0)
                    && let Some(scaled) = scale_f32(&base, *fv)
                    && set_nested(orig, name, target, pk, sk, scaled)
                {
                    n += 1;
                }
            }
            Target::NestedRgb(pk, sk) => {
                if let Some(base) = resolve_nested(orig, name, pk, sk, 0)
                    && let Some(scaled) = scale_rgb(&base, *fv)
                    && set_nested(orig, name, target, pk, sk, scaled)
                {
                    n += 1;
                }
            }
        }
    }
    n
}

fn base_palette_entry(orig: &BM<String, Byml>, map: &str, area: &AreaConfig) -> Option<String> {
    let exact: String = palette_entry_path(map);
    if orig.contains_key(&exact) {
        return Some(exact);
    }
    let stem: &str = map.split('_').next().unwrap_or(map);
    let stem_path: String = palette_entry_path(stem);
    if orig.contains_key(&stem_path) {
        return Some(stem_path);
    }
    let mut matches: Vec<&String> = Vec::new();
    for k in orig.keys() {
        let Some(file) = k.strip_prefix(RES_ENV_DIR) else {
            continue;
        };
        if is_excluded(k) {
            continue;
        }
        if area.palettes.iter().any(|p| file.starts_with(p.as_str())) {
            matches.push(k);
        }
    }
    if let Some(noon) = matches.iter().find(|k| k.contains("_3_Noon") || k.contains("_Noon")) {
        return Some((*noon).clone());
    }
    if let Some(first) = matches.first() {
        return Some((*first).clone());
    }
    if orig.contains_key(FALLBACK_PALETTE) {
        return Some(FALLBACK_PALETTE.to_string());
    }
    orig.keys().find(|k| k.starts_with(RES_ENV_DIR) && !is_excluded(k)).cloned()
}

pub fn add_cloned_palettes(es: &mut Vec<Entry>, p: &DarknessPlan, cfg: &Config) -> Res<usize> {
    let mut orig: BM<String, Byml> = BM::new();
    for e in es.iter() {
        if PALETTE_DIRS.iter().any(|d| e.name.starts_with(d)) {
            orig.insert(e.name.clone(), Byml::parse(&e.data)?);
        }
    }
    let mut added: usize = 0;
    for mp in p.maps.values() {
        let Some(area) = cfg.areas.get(&mp.area) else {
            continue;
        };
        let Some(base_name) = base_palette_entry(&orig, &mp.map, area) else {
            continue;
        };
        let Some(base_byml) = orig.get(&base_name) else {
            continue;
        };
        for (tier, pal_name) in &mp.palettes {
            let entry_name: String = palette_entry_path(pal_name);
            if es.iter().any(|e| e.name == entry_name) {
                continue;
            }
            let factors: BM<String, f32> = tier_factors(area, &cfg.default, *tier);
            let mut cloned: Byml = base_byml.clone();
            cloned.root.set("Name", Node::Str(pal_name.clone()));
            apply_factors(&orig, &base_name, &mut cloned, &factors);
            let data: Vec<u8> = cloned.write()?;
            es.push(Entry { name: entry_name, data });
            added += 1;
        }
    }
    Ok(added)
}

fn area_bgm_cond(name: &str, op: u8) -> Vec<u8> {
    let total: usize = 20 + name.len() + 1;
    let mut out: Vec<u8> = Vec::with_capacity(total);
    out.push(0x43);
    out.push(0x31);
    out.extend_from_slice(&(total as u16).to_le_bytes());
    out.extend_from_slice(&[0x08, 0x00, 0x01, 0x0b, op, 0x01, 0x02, 0x00, 0x09, 0x01, 0x0b, 0x00, 0x0a, 0x00, 0x04, 0x00]);
    out.extend_from_slice(name.as_bytes());
    out.push(0x00);
    out
}

fn register_area_bgm_players(raw: &[u8], tracks: &BS<String>) -> Res<Vec<u8>> {
    let mut b: Byml = Byml::parse(raw)?;
    let mut cloned: Vec<String> = Vec::new();
    {
        let Some(Node::Map(bgms)) = b.root.get_mut("BGM") else {
            return Err(bad("bgm.Product missing BGM map"));
        };
        let mut to_add: Vec<(String, Node)> = Vec::new();
        for t in tracks {
            let player: String = area_bgm_player_name(t);
            if player == *t || bgms.iter().any(|(k, _)| k == &player) {
                continue;
            }
            let Some((_, src)) = bgms.iter().find(|(k, _)| k == t) else {
                return Err(bad(&format!("bgm.Product missing source track {t}")));
            };
            let mut copy: Node = src.clone();
            let start_cond: Vec<u8> = area_bgm_cond(&player, 0x06);
            copy.set("StartConditionBin", Node::Bin(start_cond.clone()));
            copy.set("StopConditionBin", Node::Bin(area_bgm_cond(&player, 0x07)));
            if let Some(Node::Arr(nodes)) = copy.get_mut("Node") {
                for nd in nodes.iter_mut() {
                    if nd.get("Type").and_then(Node::as_str) == Some("Start")
                        && let Some(Node::Arr(trs)) = nd.get_mut("Transition")
                    {
                        for tr in trs.iter_mut() {
                            if tr.get("ConditionBin").is_some() {
                                tr.set("ConditionBin", Node::Bin(start_cond.clone()));
                            }
                        }
                    }
                }
            }
            to_add.push((player.clone(), copy));
            cloned.push(player);
        }
        if !to_add.is_empty() {
            bgms.extend(to_add);
            bgms.sort_by(|a, b| a.0.cmp(&b.0));
        }
    }
    if !cloned.is_empty() {
        let Some(Node::Arr(hier)) = b.root.get_mut("Hierarchy") else {
            return Err(bad("bgm.Product missing Hierarchy"));
        };
        let mut inserted: bool = false;
        for ls in hier.iter_mut() {
            if ls.get("Name").and_then(Node::as_str) != Some("MainLayerSet") {
                continue;
            }
            if let Some(Node::Arr(layers)) = ls.get_mut("Underlayer") {
                for layer in layers.iter_mut() {
                    if layer.get("Name").and_then(Node::as_str) != Some("L_Area") {
                        continue;
                    }
                    if let Some(Node::Arr(players)) = layer.get_mut("Underlayer") {
                        for p in &cloned {
                            if !players.iter().any(|n| n.get("Name").and_then(Node::as_str) == Some(p.as_str())) {
                                players.push(Node::Map(vec![
                                    ("Name".to_string(), Node::Str(p.clone())),
                                    ("Type".to_string(), Node::Str("Player".to_string())),
                                ]));
                            }
                        }
                        inserted = true;
                    }
                }
            }
        }
        if !inserted {
            return Err(bad("bgm.Product missing MainLayerSet/L_Area"));
        }
    }
    b.write()
}

fn register_bgm_params(es: &mut [Entry], tracks: &BS<String>) -> Res<bool> {
    if tracks.is_empty() {
        return Ok(false);
    }
    let Some(entry) = es.iter_mut().find(|e| e.name == BGM_GENERAL_PARAM) else {
        return Err(bad("Bootup pack missing BGMGeneralParam_Default"));
    };
    let mut b: Byml = Byml::parse(&entry.data)?;
    let Some(Node::Map(params)) = b.root.get_mut("BgmParams") else {
        return Err(bad("BGMGeneralParam_Default missing BgmParams map"));
    };
    let mut changed: bool = false;
    for t in tracks {
        let player: String = area_bgm_player_name(t);
        if !params.iter().any(|(k, _)| k == &player) {
            params.push((player, Node::Str(BGM_AREA_PROC.to_string())));
            changed = true;
        }
    }
    if changed {
        params.sort_by(|a, b| a.0.cmp(&b.0));
        entry.data = b.write()?;
    }
    Ok(changed)
}

pub fn map_names(seed: &str, level: i64) -> Res<BS<String>> {
    if level <= 0 {
        return Ok(BS::new());
    }
    let cfg: &Config = config()?;
    let p: DarknessPlan = plan(seed, level, cfg);
    Ok(p.maps.keys().cloned().collect())
}

pub fn stage(rf: &mut Romfs, have: Have, seed: &str, level: i64, notes: &mut Vec<String>) -> Res<Vec<Out>> {
    let mut ignored: Vec<(String, crate::enemy_rando::data::Age, [f64; 3], u32)> = Vec::new();
    stage_with_joints(rf, have, seed, level, notes, &mut ignored)
}

pub fn stage_with_joints(
    rf: &mut Romfs,
    have: Have,
    seed: &str,
    level: i64,
    notes: &mut Vec<String>,
    joints_out: &mut Vec<(String, crate::enemy_rando::data::Age, [f64; 3], u32)>,
) -> Res<Vec<Out>> {
    let cfg: &Config = config()?;
    let p: DarknessPlan = plan(seed, level, cfg);
    if p.is_empty() {
        return Ok(Vec::new());
    }
    let mut outs: Vec<Out> = Vec::new();
    let (z, old, mut es): (Vec<u8>, usize, Vec<Entry>) = hook::opened(rf, have, PALETTES)?;
    let added: usize = add_cloned_palettes(&mut es, &p, cfg)?;
    if added == 0 {
        return Err(bad("no cloned palette was created"));
    }
    let out: Vec<u8> = sarc::write(&es)?;
    outs.push(Out { path: PALETTES.to_string(), old, new: out.len(), z: zs::compress_raw(&out, zs::dict_of(&z))? });
    let tracks: BS<String> = p.maps.values().filter(|m| !m.bgm.is_empty()).map(|m| m.bgm.clone()).collect();
    if tracks.iter().any(|t| area_bgm_player_name(t) != *t) {
        outs.push(edit_zs(rf, have, BGM_TABLE, |raw| register_area_bgm_players(raw, &tracks))?);
    }
    let (bz, bold, mut bes): (Vec<u8>, usize, Vec<Entry>) = hook::opened(rf, have, crate::key_log::MENU_PACK)?;
    if register_bgm_params(&mut bes, &tracks)? {
        let bout: Vec<u8> = sarc::write(&bes)?;
        outs.push(Out {
            path: crate::key_log::MENU_PACK.to_string(),
            old: bold,
            new: bout.len(),
            z: zs::compress_raw(&bout, zs::dict_of(&bz))?,
        });
    }
    if !p.flags.is_empty() {
        let flag_refs: Vec<&str> = p.flags.iter().map(String::as_str).collect();
        outs.push(edit_zs(rf, have, crate::chest_slot::LIST, |raw| saved_flags::register_list(raw, &flag_refs))?);
    }
    let dyn_outs: Vec<Out> = dynamic::stage_all_with_joints(rf, have, &p, joints_out)?;
    let dyn_count: usize = dyn_outs.len();
    outs.extend(dyn_outs);
    notes.push(format!(
        "Extra Darkness: cursed {} host areas and {} linked areas ({added} cloned tier palettes, {} saved flags, {dyn_count} dynamic files).",
        p.host_areas.len(),
        p.linked_areas.len(),
        p.flags.len()
    ));
    Ok(outs)
}

pub fn register_env_palettes(rf: &mut Romfs, pack: &Pack, rst: &mut Option<Rst>) -> Res<()> {
    if rst.is_none() {
        *rst = Some(crate::rsizetable::load(rf)?);
    }
    if let Some(t) = rst.as_mut()
        && t.get(FALLBACK_PALETTE).is_some()
    {
        let raw_pack: Vec<u8> = rf.read_zs(PALETTES)?;
        let orig_es: Vec<Entry> = sarc::parse(&raw_pack)?;
        let peers: Vec<(String, usize)> = orig_es
            .iter()
            .filter(|e| e.name.starts_with(RES_ENV_DIR))
            .map(|e| (e.name.clone(), e.data.len()))
            .collect();
        let staged_root: PB = pack.work.join("romfs");
        if let Some(z) = crate::staging::staged(&staged_root, PALETTES)? {
            let new_es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&z)?)?;
            for e in &new_es {
                if e.name.starts_with(RES_ENV_DIR) && !orig_es.iter().any(|o| o.name == e.name) {
                    let sz: u32 = file_size(t, &peers, &e.name, e.data.len())?;
                    t.set_size(&e.name, sz)?;
                }
            }
        }
    }
    Ok(())
}

pub fn write(rf: &mut Romfs, pack: &Pack, rst: &mut Option<Rst>, seed: &str, level: i64) -> Res<usize> {
    if level <= 0 {
        return Ok(0);
    }
    let cfg: &Config = config()?;
    let p: DarknessPlan = plan(seed, level, cfg);
    if p.is_empty() {
        return Ok(0);
    }
    let written: usize = dynamic::write_packs(rf, pack, rst, &p)?;
    register_env_palettes(rf, pack, rst)?;
    if let Some(t) = rst.as_mut()
        && let Some(cur) = t.get(BGM_GENERAL_PARAM)
    {
        let staged_root: PB = pack.work.join("romfs");
        if let Some(z) = crate::staging::staged(&staged_root, crate::key_log::MENU_PACK)? {
            let orig_boot: Vec<Entry> = sarc::parse(&rf.read_zs(crate::key_log::MENU_PACK)?)?;
            let new_boot: Vec<Entry> = sarc::parse(&rf.zs.decompress(&z)?)?;
            if let (Some(oe), Some(ne)) = (sarc::get(&orig_boot, BGM_GENERAL_PARAM), sarc::get(&new_boot, BGM_GENERAL_PARAM))
                && ne.data.len() > oe.data.len()
            {
                let delta: u64 = (ne.data.len() - oe.data.len()) as u64;
                let grown: u64 = crate::rsizetable::align(u64::from(cur) + delta * 4 + 4096);
                let sz: u32 = u32::try_from(grown).unwrap_or(u32::MAX);
                t.set_size(BGM_GENERAL_PARAM, sz)?;
            }
        }
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::{audit, Ainb};

    fn mk_byml(entries: Vec<(&str, Node)>) -> Vec<u8> {
        let mut m: Vec<(String, Node)> = entries.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        m.sort_by(|a, b| a.0.cmp(&b.0));
        Byml { root: Node::Map(m), version: 7, big: false }.write().unwrap()
    }

    fn rgb(r: f32, g: f32, b: f32, a: f32) -> Node {
        Node::Map(vec![
            ("A".to_string(), Node::F32(a)),
            ("B".to_string(), Node::F32(b)),
            ("G".to_string(), Node::F32(g)),
            ("R".to_string(), Node::F32(r)),
        ])
    }

    #[test]
    fn embedded_config_parses_and_validates_v2_schema() {
        let cfg: &Config = config().unwrap();
        assert_eq!(cfg.version, 2);
        assert_eq!(cfg.bgm_candidates.len(), 6);
        assert_eq!(cfg.default.hands, HandsConfig { max_active: 6, interval_frames: 300 });
        assert_eq!(cfg.areas.len(), 34);
        let host_count: usize = cfg.areas.values().filter(|a| a.dead_hands >= 1).count();
        let linked_count: usize = cfg.areas.values().filter(|a| a.cursed_by.is_some()).count();
        assert_eq!(host_count, 27);
        assert_eq!(linked_count, 7);
        assert_eq!(cfg.areas.get("HyruleField").unwrap().dead_hands, 3);
        assert_eq!(cfg.areas.get("KokiriForestAdult").unwrap().dead_hands, 2);
        assert_eq!(cfg.areas.get("KokiriForestChild").unwrap().cursed_by.as_deref(), Some("LostWoods"));
        assert_eq!(cfg.areas.get("MarketChild").unwrap().cursed_by.as_deref(), Some("HyruleField"));
        assert_eq!(cfg.areas.get("MarketAdult").unwrap().dead_hands, 1);
        assert_eq!(cfg.areas.get("KakarikoVillage").unwrap().cursed_by.as_deref(), Some("Graveyard"));
        assert_eq!(cfg.areas.get("GoronCity").unwrap().cursed_by.as_deref(), Some("DeathMountainTrail"));
        assert_eq!(cfg.areas.get("ZorasDomain").unwrap().cursed_by.as_deref(), Some("ZorasFountain"));
        assert_eq!(cfg.areas.get("HyruleCastle").unwrap().cursed_by.as_deref(), Some("HyruleField"));
        assert_eq!(cfg.areas.get("TempleOfTime").unwrap().cursed_by.as_deref(), Some("HyruleField"));
        assert_eq!(cfg.areas.get("DekuTree").unwrap().maps, vec!["InsideTheDekuTree"]);
        assert_eq!(cfg.areas.get("JabuJabu").unwrap().maps, vec!["InsideJabuJabuBelly"]);
        assert!(cfg.areas.get("TempleOfTime").unwrap().maps.is_empty());
        assert_eq!(cfg.default.factors.get("ambient"), Some(&0.05));
        for bad_json in [
            r#"{"version":1,"bgm_candidates":["BGM_ShadowTemple"],"default":{"storm":false,"factors":{}},"areas":{"A":{"maps":[],"palettes":[],"dead_hands":1}}}"#,
            r#"{"version":2,"bgm_candidates":[],"default":{"storm":false,"factors":{}},"areas":{"A":{"maps":[],"palettes":[],"dead_hands":1}}}"#,
            r#"{"version":2,"bgm_candidates":["BGM_ShadowTemple"],"default":{"storm":false,"factors":{"bgdif":17.0}},"areas":{"A":{"maps":[],"palettes":[],"dead_hands":1}}}"#,
            r#"{"version":2,"bgm_candidates":["BGM_ShadowTemple"],"default":{"storm":false,"factors":{"bgdif":-0.1}},"areas":{"A":{"maps":[],"palettes":[],"dead_hands":1}}}"#,
            r#"{"version":2,"bgm_candidates":["BGM_ShadowTemple"],"default":{"storm":false,"factors":{"bogus":0.5}},"areas":{"A":{"maps":[],"palettes":[],"dead_hands":1}}}"#,
            r#"{"version":2,"bgm_candidates":["BGM_ShadowTemple"],"default":{"storm":false,"factors":{}},"areas":{"A":{"maps":[],"palettes":[],"dead_hands":4}}}"#,
            r#"{"version":2,"bgm_candidates":["BGM_ShadowTemple"],"default":{"storm":false,"factors":{}},"areas":{"A":{"maps":[],"palettes":[],"dead_hands":0}}}"#,
            r#"{"version":2,"bgm_candidates":["BGM_ShadowTemple"],"default":{"storm":false,"factors":{}},"areas":{"A":{"maps":[],"palettes":[],"dead_hands":1,"cursed_by":"A"}}}"#,
            r#"{"version":2,"bgm_candidates":["BGM_ShadowTemple"],"default":{"storm":false,"factors":{}},"areas":{"A":{"maps":[],"palettes":[],"dead_hands":0,"cursed_by":"A"}}}"#,
            r#"{"version":2,"bgm_candidates":["BGM_ShadowTemple"],"default":{"storm":false,"factors":{}},"areas":{"A":{"maps":[],"palettes":[],"dead_hands":0,"cursed_by":"Missing"}}}"#,
            r#"{"version":2,"bgm_candidates":["BGM_ShadowTemple"],"default":{"storm":false,"factors":{}},"areas":{"H":{"maps":[],"palettes":[],"dead_hands":1},"A":{"maps":[],"palettes":[],"dead_hands":0,"cursed_by":"H"},"B":{"maps":[],"palettes":[],"dead_hands":0,"cursed_by":"A"}}}"#,
            r#"{"version":2,"bgm_candidates":["BGM_ShadowTemple"],"default":{"storm":false,"factors":{}},"areas":{"A":{"maps":[],"palettes":[],"dead_hands":1,"bgm":"BGM_NotInPool"}}}"#,
            r#"{"version":2,"bgm_candidates":["BGM_ShadowTemple"],"default":{"storm":false,"factors":{}},"areas":{"A":{"maps":[],"palettes":[],"dead_hands":1,"tier_overrides":{"super":{"hemi":0.1}}}}}"#,
        ] {
            assert!(parse_config(bad_json).is_err(), "expected error for {bad_json}");
        }
    }

    #[test]
    fn tier_factors_interpolates_and_respects_overrides() {
        let cfg: &Config = config().unwrap();
        let mut area: AreaConfig = cfg.areas.get("HyruleField").unwrap().clone();
        let super_f: BM<String, f32> = tier_factors(&area, &cfg.default, Tier::Super);
        let med_f: BM<String, f32> = tier_factors(&area, &cfg.default, Tier::Medium);
        let lit_f: BM<String, f32> = tier_factors(&area, &cfg.default, Tier::Little);
        let norm_f: BM<String, f32> = tier_factors(&area, &cfg.default, Tier::Normal);
        assert!(norm_f.is_empty());
        assert!((super_f["bgdif"] - 0.0).abs() < 1e-6);
        assert!((med_f["bgdif"] - 0.0).abs() < 1e-6);
        assert!((lit_f["bgdif"] - 0.02).abs() < 1e-6);
        assert!((super_f["hemi"] - 0.06).abs() < 1e-6);
        assert!((med_f["hemi"] - 0.201).abs() < 1e-5);
        assert!((lit_f["hemi"] - 0.436).abs() < 1e-5);
        assert!((super_f["specular"] - 0.0).abs() < 1e-6);
        let mut med_ov: BM<String, f32> = BM::new();
        med_ov.insert("hemi".to_string(), 0.33);
        area.tier_overrides.insert("medium".to_string(), med_ov);
        let med_overridden: BM<String, f32> = tier_factors(&area, &cfg.default, Tier::Medium);
        assert!((med_overridden["hemi"] - 0.33).abs() < 1e-6);
        assert!((med_overridden["bgdif"] - 0.0).abs() < 1e-6);
    }

    #[test]
    fn plan_is_deterministic_and_resolves_links_flags_palettes_and_bgm() {
        let cfg: &Config = config().unwrap();
        let p0: DarknessPlan = plan("seed-a", 0, cfg);
        assert!(p0.is_empty());
        assert!(p0.maps.is_empty());
        assert!(p0.flags.is_empty());
        assert!(p0.linked_areas.is_empty());

        let host_total: usize = cfg.areas.values().filter(|a| a.dead_hands >= 1).count();
        let p5a: DarknessPlan = plan("seed-a", 5, cfg);
        let p5b: DarknessPlan = plan("seed-a", 5, cfg);
        assert_eq!(p5a, p5b);
        assert_eq!(p5a.host_areas.len(), (host_total * 5 + 5) / 10);
        let p5_other: DarknessPlan = plan("seed-b", 5, cfg);
        assert_eq!(p5_other.host_areas.len(), p5a.host_areas.len());
        assert_ne!(p5a.host_areas, p5_other.host_areas);

        let p10: DarknessPlan = plan("seed-a", 10, cfg);
        assert_eq!(p10.host_areas.len(), host_total);
        assert_eq!(p10.linked_areas.len(), 7);

        let gy_c: &MapPlan = p10.maps.get("Graveyard_Child").unwrap();
        assert!(gy_c.is_host);
        assert_eq!(gy_c.flags, vec!["Ootrr_Darkness_Graveyard_Child_0"]);
        assert_eq!(gy_c.palettes.len(), 1);
        assert_eq!(gy_c.palettes.get(&Tier::Super).map(String::as_str), Some("OotrrDark_Graveyard_Child_Super"));
        assert!(cfg.bgm_candidates.contains(&gy_c.bgm));

        let kak_c: &MapPlan = p10.maps.get("KakarikoVillage_Child").unwrap();
        assert!(!kak_c.is_host);
        assert_eq!(kak_c.host_area, "Graveyard");
        assert_eq!(kak_c.host_maps, vec!["Graveyard_Child"]);
        assert_eq!(kak_c.flags, vec!["Ootrr_Darkness_Graveyard_Child_0"]);

        let deku: &MapPlan = p10.maps.get("InsideTheDekuTree").unwrap();
        assert!(deku.is_host);
        assert_eq!(deku.dead_hands, 2);
        assert_eq!(deku.flags, vec!["Ootrr_Darkness_InsideTheDekuTree_0", "Ootrr_Darkness_InsideTheDekuTree_1"]);
        assert_eq!(deku.palettes.get(&Tier::Super).map(String::as_str), Some("OotrrDark_InsideTheDekuTree_Super"));
        assert_eq!(deku.palettes.get(&Tier::Medium).map(String::as_str), Some("OotrrDark_InsideTheDekuTree_Med"));
    }

    #[test]
    fn excluded_palettes_and_shared_parents_are_never_darkened() {
        for p in [
            "WorldMgr/ResEnvPalette/Parent_Field.game__wm__ResEnvPalette.bgyml",
            "WorldMgr/ResEnvPalette/Parent_Dungeon.game__wm__ResEnvPalette.bgyml",
            "WorldMgr/ResEnvPalette/Default.game__wm__ResEnvPalette.bgyml",
            "WorldMgr/ResEnvPalette/Dm_Kokiri_0050.game__wm__ResEnvPalette.bgyml",
            "WorldMgr/ResEnvPalette/Demo_Tapestry.game__wm__ResEnvPalette.bgyml",
            "WorldMgr/ResEnvPalette/SageRoom.game__wm__ResEnvPalette.bgyml",
            "WorldMgr/ResEnvPalette/EnemyMuseum.game__wm__ResEnvPalette.bgyml",
            "WorldMgr/ResEnvPalette/BossRushIntervalRoom.game__wm__ResEnvPalette.bgyml",
            "WorldMgr/ResEnvPalette/FinalBattleField.game__wm__ResEnvPalette.bgyml",
            "WorldMgr/ResEnvPaletteTimeTable/MainField_Bluesky.game__wm__ResEnvPaletteTimeTable.bgyml",
        ] {
            assert!(is_excluded(p), "should exclude {p}");
        }
        assert!(!is_excluded("WorldMgr/ResEnvPalette/KokiriForest_Noon.game__wm__ResEnvPalette.bgyml"));
        assert!(!is_excluded("WorldMgr/ResFixedEnvPalette/DodongoCavern.game__wm__ResFixedEnvPaletteParam.bgyml"));
        assert!(!is_excluded("WorldMgr/ResEnvPaletteAreaUnique/KokiriForest.game__wm__ResEnvPaletteAreaUnique.bgyml"));
    }

    #[test]
    fn bug_dungeon_exposure_and_bgm_flag() {
        let cfg: &Config = config().unwrap();
        let parent_name: String = "WorldMgr/ResEnvPalette/Parent_Dungeon.game__wm__ResEnvPalette.bgyml".to_string();
        let deku_name: String = "WorldMgr/ResEnvPalette/InsideTheDekuTree.game__wm__ResEnvPalette.bgyml".to_string();
        let hf_name: String = "WorldMgr/ResEnvPalette/MainField_Bluesky_3_Noon.game__wm__ResEnvPalette.bgyml".to_string();
        let parent_raw: Vec<u8> = mk_byml(vec![
            ("AmbientIntensity", Node::F32(1.0)),
            ("BgDifIntensity", Node::F32(2.0)),
            ("DirectionalLightBounceScale", Node::F32(1.0)),
            ("ExposureValue", Node::F32(1.25)),
            ("FogColor", rgb(0.5, 0.4, 0.2, 1.0)),
            ("HemiLightIntensity", Node::F32(1.0)),
            ("SubCharaLightIntensity", Node::F32(1.0)),
            ("VolumeFogMainLightScale", Node::F32(0.8)),
            ("VolumeFogProbeBounceLightScale", Node::F32(0.8)),
            ("VolumeFogProbeSkyLightScale", Node::F32(0.8)),
        ]);
        let deku_raw: Vec<u8> = mk_byml(vec![
            ("$parent", Node::Str("Work/WorldMgr/ResEnvPalette/Parent_Dungeon.game__wm__ResEnvPalette.gyml".to_string())),
            ("ExposureValue", Node::F32(3.0)),
            ("Name", Node::Str("VanillaDeku".to_string())),
        ]);
        let hf_raw: Vec<u8> = mk_byml(vec![
            ("BgDifIntensity", Node::F32(100000.0)),
            ("ExposureValue", Node::F32(14.0)),
            ("Name", Node::Str("MainField_Bluesky_3_Noon".to_string())),
        ]);
        let mut es: Vec<Entry> = vec![
            Entry { name: parent_name.clone(), data: parent_raw.clone() },
            Entry { name: deku_name.clone(), data: deku_raw.clone() },
            Entry { name: hf_name.clone(), data: hf_raw.clone() },
        ];
        let p: DarknessPlan = plan("clone-test", 10, cfg);
        let added: usize = add_cloned_palettes(&mut es, &p, cfg).unwrap();
        assert!(added >= 2);
        assert_eq!(es[0].data, parent_raw);
        assert_eq!(es[1].data, deku_raw);
        assert_eq!(es[2].data, hf_raw);
        let super_entry: &Entry = es
            .iter()
            .find(|e| e.name == palette_entry_path("OotrrDark_InsideTheDekuTree_Super"))
            .unwrap();
        let med_entry: &Entry = es
            .iter()
            .find(|e| e.name == palette_entry_path("OotrrDark_InsideTheDekuTree_Med"))
            .unwrap();
        let hf_super: &Entry = es
            .iter()
            .find(|e| e.name == palette_entry_path("OotrrDark_HyruleField_Child_Super"))
            .unwrap();
        let s_byml: Byml = Byml::parse(&super_entry.data).unwrap();
        let m_byml: Byml = Byml::parse(&med_entry.data).unwrap();
        let hf_byml: Byml = Byml::parse(&hf_super.data).unwrap();
        assert_eq!(s_byml.root.get("Name"), Some(&Node::Str("OotrrDark_InsideTheDekuTree_Super".to_string())));
        assert_eq!(m_byml.root.get("Name"), Some(&Node::Str("OotrrDark_InsideTheDekuTree_Med".to_string())));
        assert_eq!(s_byml.root.get(EXPOSURE), Some(&Node::F32(6.0)));
        assert_eq!(m_byml.root.get(EXPOSURE), Some(&Node::F32(4.5)));
        assert_eq!(hf_byml.root.get(EXPOSURE), Some(&Node::F32(14.0)));
        assert_eq!(s_byml.root.get("BgDifIntensity"), Some(&Node::F32(0.0)));
        assert_eq!(m_byml.root.get("BgDifIntensity"), Some(&Node::F32(0.0)));
        assert_eq!(s_byml.root.get("AmbientIntensity"), Some(&Node::F32(0.05)));
        assert_eq!(s_byml.root.get("DirectionalLightBounceScale"), Some(&Node::F32(0.06)));
        assert_eq!(s_byml.root.get("SkyLightBounceScale"), Some(&Node::F32(0.06)));
        assert_eq!(s_byml.root.get("SkyLightAdhocScale"), Some(&Node::F32(0.06)));
        assert_eq!(s_byml.root.get("VolumeFogProbeBakeLightScale"), Some(&Node::F32(0.02)));
        assert_eq!(s_byml.root.get("SpecularIntensity"), Some(&Node::F32(0.0)));
        assert_eq!(s_byml.root.get("SkyCubeMapCoef"), Some(&Node::F32(0.0)));
        assert_eq!(s_byml.root.get("SubCharaLightIntensity"), Some(&Node::F32(0.06)));
        assert_eq!(s_byml.root.get("VolumeFogProbeSkyLightScale"), Some(&Node::F32(0.096)));
        assert_eq!(s_byml.root.get("VolumeFogProbeBounceLightScale"), Some(&Node::F32(0.096)));
        let bgm_es: Vec<Entry> = dynamic::build_bgm_pack(&[], "BGM_OotrrDark_BGM_ShadowTemple", "BGM_ShadowTemple").unwrap();
        let param_e: &Entry = bgm_es.iter().find(|e| e.name.contains("AreaBgmParam/")).unwrap();
        let param_b: Byml = Byml::parse(&param_e.data).unwrap();
        assert_eq!(param_b.root.get("IsIndoorBgm"), Some(&Node::Bool(false)));
        assert_eq!(param_b.root.get("AreaBgmName"), Some(&Node::Str("BGM_OotrrDark_BGM_ShadowTemple".to_string())));
        let bgm_gen_raw: Vec<u8> = mk_byml(vec![(
            "BgmParams",
            Node::Map(vec![(
                "BGM_GanonTower".to_string(),
                Node::Str("Work/Sound/Bgm/Game/BgmBaseParam/BGM_GanonTower.game__sound__BgmGanonTowerParam.gyml".to_string()),
            )]),
        )]);
        let mut boot_es: Vec<Entry> = vec![Entry { name: BGM_GENERAL_PARAM.to_string(), data: bgm_gen_raw }];
        let mut tracks: BS<String> = BS::new();
        tracks.insert("BGM_BottomOfTheWell".to_string());
        tracks.insert("BGM_GanonTower".to_string());
        assert!(register_bgm_params(&mut boot_es, &tracks).unwrap());
        let gen_b: Byml = Byml::parse(&boot_es[0].data).unwrap();
        let params: &Node = gen_b.root.get("BgmParams").unwrap();
        assert_eq!(params.get("BGM_OotrrDark_BGM_BottomOfTheWell"), Some(&Node::Str(BGM_AREA_PROC.to_string())));
        assert_eq!(
            params.get("BGM_GanonTower"),
            Some(&Node::Str("Work/Sound/Bgm/Game/BgmBaseParam/BGM_GanonTower.game__sound__BgmGanonTowerParam.gyml".to_string()))
        );
        let cond_start: Vec<u8> = area_bgm_cond("BGM_Common_Dungeon", 0x06);
        assert_eq!(cond_start.len(), 0x27);
        assert_eq!(cond_start[7], 0x0b);
        assert_eq!(cond_start[8], 0x06);
        assert_eq!(cond_start[14], 0x0b);
        assert!(cond_start.ends_with(b"BGM_Common_Dungeon\0"));
    }

    #[test]
    fn real_romfs_darkness_stage_clones_palettes_and_wires_all_maps_cleanly() {
        let dir: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !dir.is_dir() {
            return;
        }
        let cfg: &Config = config().unwrap();
        let mut rf: Romfs = Romfs::open(&dir).unwrap();
        for (ak, area) in &cfg.areas {
            for m in &area.maps {
                let sp: String = crate::difficulty::gates::map_file(m, "Static");
                assert!(rf.has(&sp).unwrap(), "configured map {ak}/{m} missing in RomFS: {sp}");
            }
        }
        let orig_pack: Vec<u8> = rf.read_zs(PALETTES).unwrap();
        let orig_es: Vec<Entry> = sarc::parse(&orig_pack).unwrap();
        let mut orig_by_name: BM<String, Vec<u8>> = BM::new();
        for e in &orig_es {
            orig_by_name.insert(e.name.clone(), e.data.clone());
        }
        let mut zero_notes: Vec<String> = Vec::new();
        assert!(stage(&mut rf, &|_| None, "dark-romfs-test", 0, &mut zero_notes).unwrap().is_empty());
        assert!(zero_notes.is_empty());
        let mut notes: Vec<String> = Vec::new();
        let outs: Vec<Out> = stage(&mut rf, &|_| None, "dark-romfs-test", 10, &mut notes).unwrap();
        assert!(!outs.is_empty());
        assert!(!notes.is_empty());
        let pack_out: &Out = outs.iter().find(|o| o.path == PALETTES).unwrap();
        let new_es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&pack_out.z).unwrap()).unwrap();
        let mut cloned_count: usize = 0;
        for e in &new_es {
            if let Some(old) = orig_by_name.get(&e.name) {
                assert_eq!(&e.data, old, "vanilla palette mutated: {}", e.name);
            } else {
                assert!(e.name.starts_with("WorldMgr/ResEnvPalette/OotrrDark_"), "unexpected new entry {}", e.name);
                let pb: Byml = Byml::parse(&e.data).unwrap();
                let stem: &str = e.name.strip_prefix(RES_ENV_DIR).unwrap().strip_suffix(RES_ENV_EXT).unwrap();
                assert_eq!(pb.root.get("Name"), Some(&Node::Str(stem.to_string())));
                cloned_count += 1;
            }
        }
        assert!(cloned_count >= 50);
        let p10: DarknessPlan = plan("dark-romfs-test", 10, cfg);
        let ed: &crate::enemy_rando::data::Data = crate::enemy_rando::data::data().unwrap();
        for mp in p10.maps.values() {
            let (_, graph_path): (String, String) = dynamic::logic_paths(&mp.map);
            let go: &Out = outs.iter().find(|o| o.path == graph_path).unwrap_or_else(|| panic!("missing graph {graph_path}"));
            let a: Ainb = Ainb::parse(&go.z).unwrap();
            assert!(audit(&a).is_empty(), "audit failed for {graph_path}: {:?}", audit(&a));
            assert_eq!(a.find_els("HoldWmSetEnvPalette").len(), mp.dead_hands as usize, "{graph_path}");
            assert_eq!(a.find_els("HoldWmSetForceDefaultEnvPalette").len(), 0, "{graph_path}");
            assert_eq!(a.find_els("HoldWmSetWeather").len(), usize::from(mp.storm), "{graph_path}");
            let want_riddle: usize = if !mp.is_host { 0 } else if mp.dead_hands == 1 { 1 } else { 2 };
            assert_eq!(a.find_els("TriggerGeneralStartReadRiddle").len(), want_riddle, "{graph_path}");
            let static_path: String = crate::difficulty::gates::map_file(&mp.map, "Static");
            let dyn_path: String = crate::difficulty::gates::map_file(&mp.map, "Dynamic");
            let so: &Out = outs.iter().find(|o| o.path == static_path).unwrap();
            let sb: Byml = Byml::parse(&rf.zs.decompress(&so.z).unwrap()).unwrap();
            let db: Byml = Byml::parse(&rf.read_zs(&dyn_path).unwrap()).unwrap();
            let acts: &[Node] = sb.root.get("Actors").and_then(Node::as_arr).unwrap();
            let mob_n: usize = acts.iter().filter(|x| x.get("Gyaml").and_then(Node::as_str) == Some(crate::custom_enemies::dead_hand::MOB_CLASS)).count();
            assert_eq!(mob_n, if mp.is_host { mp.dead_hands as usize } else { 0 }, "{static_path}");
            let bgms: Vec<&Node> = acts.iter().filter(|x| x.get("Gyaml").and_then(Node::as_str).is_some_and(|g| g.starts_with(dynamic::BGM_PREFIX))).collect();
            let want_bgms: usize = if mp.map.starts_with("HyruleField") { 4 } else { 1 };
            assert_eq!(bgms.len(), want_bgms, "{static_path}");
            assert!(bgms[0].get("Scale").is_none(), "{static_path} bgm should not have Scale");
            let bgm_links: &[Node] = bgms[0].get("Links").and_then(Node::as_arr).unwrap();
            assert_eq!(bgm_links.len(), 1, "{static_path} bgm links");
            let area_dst: u64 = match bgm_links[0].get("Dst") {
                Some(Node::U64(v)) => *v,
                other => panic!("{static_path} bgm link Dst: {other:?}"),
            };
            let area_act: &Node = acts
                .iter()
                .find(|x| crate::placement::hash_of(x) == Some(area_dst))
                .unwrap();
            assert_eq!(area_act.get("Gyaml").and_then(Node::as_str), Some("Area"), "{static_path} bgm area gyaml");
            assert_eq!(
                area_act.get("Scale"),
                Some(&Node::Arr(vec![Node::F32(2000.0), Node::F32(2000.0), Node::F32(2000.0)])),
                "{static_path} bgm area scale"
            );
            let joints: u32 = dynamic::map_joint_count(ed, &sb, &db);
            assert!(joints < dynamic::MAX_MAP_JOINTS, "{} exceeded joint budget: {joints}", mp.map);
        }
        let gdl_out: &Out = outs.iter().find(|o| o.path == crate::chest_slot::LIST).unwrap();
        let gdl: Byml = Byml::parse(&rf.zs.decompress(&gdl_out.z).unwrap()).unwrap();
        for fl in &p10.flags {
            assert!(saved_flags::has(&gdl, fl), "missing saved flag {fl}");
        }
    }

    #[test]
    fn spoiler_and_note_use_same_plan() {
        let cfg: &Config = config().unwrap();
        let p: DarknessPlan = plan("spoiler-seed", 5, cfg);
        let sp: String = spoiler("spoiler-seed", 5).unwrap();
        assert!(sp.contains(&format!("Extra Darkness, {} host areas cursed", p.host_areas.len())));
        for k in &p.host_areas {
            assert!(sp.contains(k), "spoiler missing host {k}");
        }
        for k in &p.linked_areas {
            assert!(sp.contains(k), "spoiler missing linked {k}");
        }
        assert!(sp.contains("BGM "));
        assert!(spoiler("spoiler-seed", 0).unwrap().is_empty());
        let nt: String = note(5);
        assert!(nt.contains("Extra Darkness 5/10"));
        assert!(!nt.contains(';') && !nt.contains('\u{2014}'));
    }
}
