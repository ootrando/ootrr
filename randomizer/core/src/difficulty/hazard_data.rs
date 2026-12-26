use std::collections::{BTreeMap as Map, BTreeSet as Set};
use std::sync::OnceLock as Once;

use crate::error::{Error as E, Res};
use crate::json::{self as js, Json as J};
use crate::rng::Rng;

pub const JSON: &str = include_str!("../../../../data/extra_hazards.json");
pub const FILE: &str = "data/extra_hazards.json";
pub const VERSION: i64 = 1;

#[derive(Clone, Debug, PartialEq)]
pub struct HazardData {
    pub version: i64,
    pub hazards: Vec<Hazard>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlaytestSpot {
    pub pos: [f32; 3],
    pub yaw: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hazard {
    pub id: String,
    pub maps: Vec<String>,
    pub dir: Option<String>,
    pub room: Option<i32>,
    pub can_be_used: bool,
    pub cannot_be_used_reason: Option<String>,
    pub note: Option<String>,
    pub playtest: Option<PlaytestSpot>,
    pub kind: HazardKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum HazardKind {
    GiantFireball { start: [f32; 3], end: [f32; 3], speed: f32, cooldown: f32 },
    SlidingSpike { start: [f32; 3], end: [f32; 3], speed: f32, reverse: bool },
    OrbitSpike { center: [f32; 3], radius_x: f32, radius_z: f32, yaw: f32, speed: f32, reverse: bool },
    FlameWall { pos: [f32; 3], yaw: f32, fake: bool },
    SpinningBlade { pos: [f32; 3], speed: f32 },
    FireballStorm { area: [f32; 3], size: [f32; 3], radius: Option<f32>, manager: [f32; 3], volcano: [f32; 2], anchors: Vec<[f32; 3]>, slug: Option<[f32; 3]>, interval: f32, interval_jitter: f32, fall: f32, pool_size: u32, pool_jitter: u32 },
    RoamingVolvagia { center: [f32; 3], scale: f32, lift: f32 },
    FloorSpikes { pos: [f32; 3], yaw: f32, scale: f32 },
}

impl HazardKind {
    pub fn key(&self) -> &'static str {
        match self {
            HazardKind::GiantFireball { .. } => "giant_fireball",
            HazardKind::SlidingSpike { .. } => "sliding_spike",
            HazardKind::OrbitSpike { .. } => "orbit_spike",
            HazardKind::FlameWall { .. } => "flame_wall",
            HazardKind::SpinningBlade { .. } => "spinning_blade",
            HazardKind::FireballStorm { .. } => "fireball_storm",
            HazardKind::RoamingVolvagia { .. } => "roaming_volvagia",
            HazardKind::FloorSpikes { .. } => "floor_spikes",
        }
    }
}

impl Hazard {
    pub fn dir_of<'a>(&'a self, map: &'a str) -> &'a str {
        if let Some(d) = self.dir.as_deref() {
            return d;
        }
        map.strip_suffix("_Child").or_else(|| map.strip_suffix("_Adult")).unwrap_or(map)
    }

    pub fn banc_file(&self, map: &str, suffix: &str) -> String {
        format!("Banc/{}/{map}_{suffix}.bcett.byml.zs", self.dir_of(map))
    }
}

fn bad(ctx: &str, msg: &str) -> E {
    E::Msg(format!("{FILE}: {ctx}: {msg}"))
}

fn req<'a>(obj: &'a J, key: &str, ctx: &str) -> Res<&'a J> {
    obj.get(key).ok_or_else(|| bad(ctx, &format!("missing field {key}")))
}

fn req_str<'a>(obj: &'a J, key: &str, ctx: &str) -> Res<&'a str> {
    req(obj, key, ctx)?.as_str().ok_or_else(|| bad(ctx, &format!("field {key} is not a string")))
}

fn opt_str<'a>(obj: &'a J, key: &str, ctx: &str) -> Res<Option<&'a str>> {
    match obj.get(key) {
        None | Some(J::Null) => Ok(None),
        Some(v) => v.as_str().map(Some).ok_or_else(|| bad(ctx, &format!("field {key} is not a string or null"))),
    }
}

fn req_bool(obj: &J, key: &str, ctx: &str) -> Res<bool> {
    req(obj, key, ctx)?.as_bool().ok_or_else(|| bad(ctx, &format!("field {key} is not a boolean")))
}

fn opt_bool(obj: &J, key: &str, default: bool, ctx: &str) -> Res<bool> {
    match obj.get(key) {
        None => Ok(default),
        Some(v) => v.as_bool().ok_or_else(|| bad(ctx, &format!("field {key} is not a boolean"))),
    }
}

fn as_f32(v: &J, ctx: &str, key: &str) -> Res<f32> {
    let n: f64 = v.as_f64().ok_or_else(|| bad(ctx, &format!("field {key} is not a number")))?;
    if !n.is_finite() {
        return Err(bad(ctx, &format!("field {key} is not finite")));
    }
    Ok(n as f32)
}

fn req_f32(obj: &J, key: &str, ctx: &str) -> Res<f32> {
    as_f32(req(obj, key, ctx)?, ctx, key)
}

fn opt_f32(obj: &J, key: &str, default: f32, ctx: &str) -> Res<f32> {
    match obj.get(key) {
        None => Ok(default),
        Some(v) => as_f32(v, ctx, key),
    }
}

fn req_pos_f32(obj: &J, key: &str, ctx: &str) -> Res<f32> {
    let v: f32 = req_f32(obj, key, ctx)?;
    if v <= 0.0 {
        return Err(bad(ctx, &format!("field {key} must be > 0")));
    }
    Ok(v)
}

fn opt_pos_f32(obj: &J, key: &str, default: f32, ctx: &str) -> Res<f32> {
    let v: f32 = opt_f32(obj, key, default, ctx)?;
    if v <= 0.0 {
        return Err(bad(ctx, &format!("field {key} must be > 0")));
    }
    Ok(v)
}

fn opt_u32(obj: &J, key: &str, default: u32, min: u32, ctx: &str) -> Res<u32> {
    match obj.get(key) {
        None | Some(J::Null) => Ok(default),
        Some(v) => {
            let n: i64 = v.as_i64().ok_or_else(|| bad(ctx, &format!("field {key} is not an integer")))?;
            if n < i64::from(min) || n > i64::from(u32::MAX) {
                return Err(bad(ctx, &format!("field {key} must be >= {min}")));
            }
            Ok(n as u32)
        }
    }
}

fn parse_vec3(v: &J, ctx: &str, key: &str) -> Res<[f32; 3]> {
    let arr: &[J] = v.as_arr().ok_or_else(|| bad(ctx, &format!("field {key} is not an array")))?;
    if arr.len() != 3 {
        return Err(bad(ctx, &format!("field {key} must have 3 numbers")));
    }
    Ok([as_f32(&arr[0], ctx, key)?, as_f32(&arr[1], ctx, key)?, as_f32(&arr[2], ctx, key)?])
}

fn req_vec3(obj: &J, key: &str, ctx: &str) -> Res<[f32; 3]> {
    parse_vec3(req(obj, key, ctx)?, ctx, key)
}

fn parse_vec2(v: &J, ctx: &str, key: &str) -> Res<[f32; 2]> {
    let arr: &[J] = v.as_arr().ok_or_else(|| bad(ctx, &format!("field {key} is not an array")))?;
    if arr.len() != 2 {
        return Err(bad(ctx, &format!("field {key} must have 2 numbers")));
    }
    Ok([as_f32(&arr[0], ctx, key)?, as_f32(&arr[1], ctx, key)?])
}

fn opt_nonneg_f32(obj: &J, key: &str, def: f32, ctx: &str) -> Res<f32> {
    let v: f32 = opt_f32(obj, key, def, ctx)?;
    if v < 0.0 {
        return Err(bad(ctx, &format!("field {key} must be >= 0")));
    }
    Ok(v)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

fn parse_maps(obj: &J, ctx: &str) -> Res<Vec<String>> {
    match (obj.get("map"), obj.get("maps")) {
        (Some(m), None) => {
            let s: &str = m.as_str().ok_or_else(|| bad(ctx, "field map is not a string"))?;
            if s.is_empty() {
                return Err(bad(ctx, "field map is empty"));
            }
            Ok(vec![s.to_string()])
        }
        (None, Some(ms)) => {
            let arr: &[J] = ms.as_arr().ok_or_else(|| bad(ctx, "field maps is not an array"))?;
            if arr.is_empty() {
                return Err(bad(ctx, "field maps is empty"));
            }
            let mut out: Vec<String> = Vec::with_capacity(arr.len());
            let mut seen: Set<&str> = Set::new();
            for item in arr {
                let s: &str = item.as_str().ok_or_else(|| bad(ctx, "field maps entry is not a string"))?;
                if s.is_empty() || !seen.insert(s) {
                    return Err(bad(ctx, "field maps has empty or duplicate entry"));
                }
                out.push(s.to_string());
            }
            Ok(out)
        }
        (Some(_), Some(_)) => Err(bad(ctx, "set either map or maps, not both")),
        (None, None) => Err(bad(ctx, "missing field map or maps")),
    }
}

fn parse_room(obj: &J, ctx: &str) -> Res<Option<i32>> {
    match obj.get("room") {
        None | Some(J::Null) => Ok(None),
        Some(v) => {
            let n: i64 = v.as_i64().ok_or_else(|| bad(ctx, "field room is not an integer or null"))?;
            let r: i32 = i32::try_from(n).map_err(|_| bad(ctx, "field room out of i32 range"))?;
            Ok(Some(r))
        }
    }
}

fn parse_playtest(obj: &J, ctx: &str) -> Res<Option<PlaytestSpot>> {
    let Some(v) = obj.get("playtest") else {
        return Ok(None);
    };
    if matches!(v, J::Null) {
        return Ok(None);
    }
    let entries: &[(String, J)] = v.as_obj().ok_or_else(|| bad(ctx, "field playtest is not an object or null"))?;
    for (k, _) in entries {
        if k != "pos" && k != "yaw" {
            return Err(bad(ctx, &format!("unknown playtest field {k}")));
        }
    }
    let pos: [f32; 3] = req_vec3(v, "pos", ctx)?;
    let yaw: f32 = req_f32(v, "yaw", ctx)?;
    Ok(Some(PlaytestSpot { pos, yaw }))
}

fn parse_kind(obj: &J, ctx: &str) -> Res<HazardKind> {
    match req_str(obj, "kind", ctx)? {
        "giant_fireball" => {
            let start: [f32; 3] = req_vec3(obj, "start", ctx)?;
            let end: [f32; 3] = req_vec3(obj, "end", ctx)?;
            let dist: f32 = (end[0] - start[0]).hypot(end[2] - start[2]);
            if dist < 0.5 {
                return Err(bad(ctx, "giant_fireball start and end must be at least 0.5m apart"));
            }
            if (end[1] - start[1]).abs() > 0.5 {
                return Err(bad(ctx, "giant_fireball start and end heights must be within 0.5m"));
            }
            let speed: f32 = opt_pos_f32(obj, "speed", 7.0, ctx)?;
            if (speed - 7.0).abs() > 1e-4 {
                return Err(bad(ctx, "giant_fireball speed must be 7.0"));
            }
            let cooldown: f32 = opt_pos_f32(obj, "cooldown", 90.0, ctx)?;
            if (cooldown - 90.0).abs() > 1e-4 {
                return Err(bad(ctx, "giant_fireball cooldown must be 90.0"));
            }
            Ok(HazardKind::GiantFireball { start, end, speed, cooldown })
        }
        "sliding_spike" => {
            let start: [f32; 3] = req_vec3(obj, "start", ctx)?;
            let end: [f32; 3] = req_vec3(obj, "end", ctx)?;
            let dist: f32 = (end[0] - start[0]).hypot(end[2] - start[2]);
            if dist < 0.5 {
                return Err(bad(ctx, "sliding_spike start and end must be at least 0.5m apart"));
            }
            Ok(HazardKind::SlidingSpike { start, end, speed: opt_pos_f32(obj, "speed", 6.0, ctx)?, reverse: opt_bool(obj, "reverse", false, ctx)? })
        }
        "orbit_spike" => Ok(HazardKind::OrbitSpike {
            center: req_vec3(obj, "center", ctx)?,
            radius_x: req_pos_f32(obj, "radius_x", ctx)?,
            radius_z: req_pos_f32(obj, "radius_z", ctx)?,
            yaw: opt_f32(obj, "yaw", 0.0, ctx)?,
            speed: opt_pos_f32(obj, "speed", 6.0, ctx)?,
            reverse: opt_bool(obj, "reverse", true, ctx)?,
        }),
        "flame_wall" => Ok(HazardKind::FlameWall { pos: req_vec3(obj, "pos", ctx)?, yaw: opt_f32(obj, "yaw", 0.0, ctx)?, fake: opt_bool(obj, "fake", false, ctx)? }),
        "spinning_blade" => Ok(HazardKind::SpinningBlade { pos: req_vec3(obj, "pos", ctx)?, speed: opt_pos_f32(obj, "speed", 55.0, ctx)? }),
        "fireball_storm" => {
            let area: [f32; 3] = req_vec3(obj, "area", ctx)?;
            let radius: Option<f32> = match obj.get("radius") {
                None | Some(J::Null) => None,
                Some(v) => {
                    let n: f32 = as_f32(v, ctx, "radius")?;
                    if n <= 0.0 {
                        return Err(bad(ctx, "field radius must be > 0"));
                    }
                    Some(n)
                }
            };
            let size: [f32; 3] = match obj.get("size") {
                Some(v) if !matches!(v, J::Null) => parse_vec3(v, ctx, "size")?,
                _ => match radius {
                    Some(r) => [r * 2.0, 20.0, r * 2.0],
                    None => return Err(bad(ctx, "missing required field size or radius")),
                },
            };
            let manager: [f32; 3] = match obj.get("manager") {
                Some(v) if !matches!(v, J::Null) => parse_vec3(v, ctx, "manager")?,
                _ => [area[0], area[1] + 5.0, area[2]],
            };
            let volcano: [f32; 2] = match obj.get("volcano") {
                Some(v) if !matches!(v, J::Null) => parse_vec2(v, ctx, "volcano")?,
                _ => [0.0, 1.0],
            };
            let mut anchors: Vec<[f32; 3]> = Vec::new();
            if let Some(raw_anchors) = obj.get("anchors")
                && !matches!(raw_anchors, J::Null)
            {
                let arr: &[J] = raw_anchors.as_arr().ok_or_else(|| bad(ctx, "field anchors is not an array"))?;
                for a in arr {
                    anchors.push(parse_vec3(a, ctx, "anchors")?);
                }
            }
            if anchors.is_empty() && radius.is_none() {
                return Err(bad(ctx, "field anchors must not be empty when radius is omitted"));
            }
            let slug: Option<[f32; 3]> = match obj.get("slug") {
                None | Some(J::Null) => None,
                Some(v) => Some(parse_vec3(v, ctx, "slug")?),
            };
            Ok(HazardKind::FireballStorm {
                area,
                size,
                radius,
                manager,
                volcano,
                anchors,
                slug,
                interval: opt_pos_f32(obj, "interval", 300.0, ctx)?,
                interval_jitter: opt_nonneg_f32(obj, "interval_jitter", 5.0, ctx)?,
                fall: opt_pos_f32(obj, "fall", 3.5, ctx)?,
                pool_size: opt_u32(obj, "pool_size", 10, 1, ctx)?,
                pool_jitter: opt_u32(obj, "pool_jitter", 5, 0, ctx)?,
            })
        }
        "roaming_volvagia" => Ok(HazardKind::RoamingVolvagia { center: req_vec3(obj, "center", ctx)?, scale: opt_pos_f32(obj, "scale", 1.0, ctx)?, lift: opt_f32(obj, "lift", 0.0, ctx)? }),
        "floor_spikes" => Ok(HazardKind::FloorSpikes { pos: req_vec3(obj, "pos", ctx)?, yaw: opt_f32(obj, "yaw", 0.0, ctx)?, scale: opt_pos_f32(obj, "scale", 1.0, ctx)? }),
        other => Err(bad(ctx, &format!("unknown hazard kind {other}"))),
    }
}

pub fn parse(src: &str) -> Res<HazardData> {
    let root: J = js::parse(src).map_err(|e| E::Msg(format!("{FILE}: {e}")))?;
    let version: i64 = req(&root, "version", "root")?.as_i64().ok_or_else(|| bad("root", "field version is not an integer"))?;
    if version != VERSION {
        return Err(bad("root", &format!("unsupported version {version}, expected {VERSION}")));
    }
    let arr: &[J] = req(&root, "hazards", "root")?.as_arr().ok_or_else(|| bad("root", "field hazards is not an array"))?;
    let mut hazards: Vec<Hazard> = Vec::with_capacity(arr.len());
    let mut ids: Set<String> = Set::new();
    let mut volvagia_maps: Set<String> = Set::new();
    for (i, item) in arr.iter().enumerate() {
        let fallback: String = format!("hazards[{i}]");
        let id: String = req_str(item, "id", &fallback)?.to_string();
        if !valid_id(&id) {
            return Err(bad(&id, "id must match ^[a-z0-9_]+$"));
        }
        if !ids.insert(id.clone()) {
            return Err(bad(&id, "duplicate hazard id"));
        }
        let maps: Vec<String> = parse_maps(item, &id)?;
        let dir: Option<String> = opt_str(item, "dir", &id)?.map(|s| s.to_string());
        if dir.as_deref() == Some("") {
            return Err(bad(&id, "field dir must not be empty"));
        }
        let room: Option<i32> = parse_room(item, &id)?;
        let can_be_used: bool = req_bool(item, "can_be_used", &id)?;
        let cannot_be_used_reason: Option<String> = match item.get("cannot_be_used_reason") {
            None => return Err(bad(&id, "missing field cannot_be_used_reason")),
            Some(J::Null) => None,
            Some(v) => Some(v.as_str().ok_or_else(|| bad(&id, "field cannot_be_used_reason is not a string or null"))?.to_string()),
        };
        if can_be_used && cannot_be_used_reason.is_some() {
            return Err(bad(&id, "can_be_used is true so cannot_be_used_reason must be null"));
        }
        if !can_be_used && cannot_be_used_reason.as_deref().is_none_or(|s| s.trim().is_empty()) {
            return Err(bad(&id, "can_be_used is false so cannot_be_used_reason must be a non-empty string"));
        }
        let note: Option<String> = opt_str(item, "note", &id)?.map(|s| s.to_string());
        let playtest: Option<PlaytestSpot> = parse_playtest(item, &id)?;
        let kind: HazardKind = parse_kind(item, &id)?;
        if matches!(kind, HazardKind::RoamingVolvagia { .. }) {
            for m in &maps {
                if !volvagia_maps.insert(m.clone()) {
                    return Err(bad(&id, &format!("at most one roaming_volvagia per map ({m})")));
                }
            }
        }
        hazards.push(Hazard { id, maps, dir, room, can_be_used, cannot_be_used_reason, note, playtest, kind });
    }
    Ok(HazardData { version, hazards })
}

pub fn data() -> Res<&'static HazardData> {
    static CELL: Once<Res<HazardData>> = Once::new();
    match CELL.get_or_init(|| parse(JSON)) {
        Ok(d) => Ok(d),
        Err(e) => Err(E::Msg(e.to_string())),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Selection {
    pub pct: u8,
    pub total: usize,
    pub hazards: Vec<Hazard>,
    pub dmt_boulders: bool,
}

impl Selection {
    pub fn active_count(&self) -> usize {
        self.hazards.len() + usize::from(self.dmt_boulders)
    }

    pub fn is_empty(&self) -> bool {
        self.hazards.is_empty() && !self.dmt_boulders
    }

    pub fn has_traps(&self) -> bool {
        self.hazards.iter().any(|h| matches!(h.kind, HazardKind::SlidingSpike { .. } | HazardKind::OrbitSpike { .. } | HazardKind::FlameWall { .. } | HazardKind::SpinningBlade { .. } | HazardKind::FloorSpikes { .. }))
    }

    pub fn has_fake_flame_wall(&self) -> bool {
        self.hazards.iter().any(|h| matches!(h.kind, HazardKind::FlameWall { fake: true, .. }))
    }

    pub fn has_giant_fireball(&self) -> bool {
        self.hazards.iter().any(|h| matches!(h.kind, HazardKind::GiantFireball { .. }))
    }

    pub fn has_fireball_storm(&self) -> bool {
        self.hazards.iter().any(|h| matches!(h.kind, HazardKind::FireballStorm { .. }))
    }

    pub fn has_random_fireball_storm(&self) -> bool {
        self.hazards.iter().any(|h| matches!(h.kind, HazardKind::FireballStorm { radius: Some(_), .. }))
    }

    pub fn has_roaming_volvagia(&self) -> bool {
        self.hazards.iter().any(|h| matches!(h.kind, HazardKind::RoamingVolvagia { .. }))
    }

    pub fn note(&self) -> Option<String> {
        if self.pct == 0 || self.is_empty() {
            return None;
        }
        let mut by_map: Map<String, Vec<String>> = Map::new();
        for h in &self.hazards {
            let label: String = match h.room {
                Some(r) => format!("{} (r{r})", h.id),
                None => h.id.clone(),
            };
            let key: String = h.maps.join("/");
            by_map.entry(key).or_default().push(label);
        }
        let mut parts: Vec<String> = by_map.into_iter().map(|(m, mut xs)| {
            xs.sort();
            format!("{m}: {}", xs.join(", "))
        }).collect();
        if self.dmt_boulders {
            parts.push("DeathMountainTrail_Adult: dmt_boulders".to_string());
        }
        Some(format!("Extra hazards ({}%): {} of {} active ({}).", self.pct, self.active_count(), self.total, parts.join("; ")))
    }
}

pub fn select(data: &HazardData, pct: u8, seed: &str) -> Selection {
    let usable: Vec<&Hazard> = data.hazards.iter().filter(|h| h.can_be_used).collect();
    let total: usize = usable.len() + 1;
    let clamped: u8 = pct.min(100);
    if clamped == 0 {
        return Selection { pct: 0, total, hazards: Vec::new(), dmt_boulders: false };
    }
    let mut order: Vec<usize> = (0..total).collect();
    let mut rng: Rng = Rng::from_text(&format!("{seed} ootrr extra hazards"));
    for i in (1..order.len()).rev() {
        let j: usize = rng.below((i + 1) as u64) as usize;
        order.swap(i, j);
    }
    let keep: usize = ((total as f64) * (clamped as f64) / 100.0).round() as usize;
    let mut hazards: Vec<Hazard> = Vec::new();
    let mut dmt_boulders: bool = false;
    for idx in order.into_iter().take(keep) {
        if idx < usable.len() {
            hazards.push(usable[idx].clone());
        } else {
            dmt_boulders = true;
        }
    }
    Selection { pct: clamped, total, hazards, dmt_boulders }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feat_extra_hazards_json_migrates_all_spots_and_matches_schema() {
        let d: &HazardData = data().unwrap();
        assert_eq!(d.version, VERSION);
        assert!(!d.hazards.is_empty());
        let schema: J = js::parse(include_str!("../../../../data/schemas/extra_hazards.schema.json")).unwrap();
        let kinds: &[J] = schema.get("$defs").and_then(|x| x.get("hazard")).and_then(|x| x.get("properties")).and_then(|x| x.get("kind")).and_then(|x| x.get("enum")).and_then(|x| x.as_arr()).unwrap();
        assert_eq!(kinds.len(), 8);
        let schema_kinds: Set<&str> = kinds.iter().filter_map(|k| k.as_str()).collect();
        for h in &d.hazards {
            assert!(valid_id(&h.id), "invalid id {}", h.id);
            assert!(!h.maps.is_empty(), "empty maps for {}", h.id);
            assert!(schema_kinds.contains(h.kind.key()), "unknown kind {}", h.kind.key());
        }
        let fixture: &str = r#"{"version":1,"hazards":[{"id":"gb1","kind":"giant_fireball","map":"FireTemple","room":1,"can_be_used":true,"cannot_be_used_reason":null,"start":[0,10,0],"end":[8,10,0]},{"id":"ss1","kind":"sliding_spike","map":"SpiritTemple","room":0,"can_be_used":true,"cannot_be_used_reason":null,"start":[0,1,0],"end":[4,1,0]},{"id":"os1","kind":"orbit_spike","map":"ShadowTemple","room":12,"can_be_used":true,"cannot_be_used_reason":null,"center":[0,1,0],"radius_x":3,"radius_z":3},{"id":"fw_fake","kind":"flame_wall","map":"FireTemple","room":1,"can_be_used":true,"cannot_be_used_reason":null,"pos":[1,2,3],"yaw":0.5,"fake":true},{"id":"sb1","kind":"spinning_blade","map":"ShadowTemple","room":5,"can_be_used":true,"cannot_be_used_reason":null,"pos":[1,2,3]},{"id":"fs1","kind":"fireball_storm","maps":["HyruleField_Adult"],"dir":"HyruleField","can_be_used":true,"cannot_be_used_reason":null,"area":[0,0,0],"size":[10,10,10],"manager":[0,20,0],"volcano":[100,100],"anchors":[[1,0,1]]},{"id":"rv1","kind":"roaming_volvagia","map":"HyruleField_Adult","dir":"HyruleField","can_be_used":true,"cannot_be_used_reason":null,"center":[0,0,0]},{"id":"st_spikes","kind":"floor_spikes","map":"ShadowTemple","room":5,"can_be_used":true,"cannot_be_used_reason":null,"pos":[4,5,6],"yaw":1.57,"scale":0.75}]}"#;
        let parsed: HazardData = parse(fixture).unwrap();
        assert_eq!(parsed.hazards.len(), 8);
        assert_eq!(parsed.hazards[0].kind, HazardKind::GiantFireball { start: [0.0, 10.0, 0.0], end: [8.0, 10.0, 0.0], speed: 7.0, cooldown: 90.0 });
        assert_eq!(parsed.hazards[3].kind, HazardKind::FlameWall { pos: [1.0, 2.0, 3.0], yaw: 0.5, fake: true });
        assert_eq!(parsed.hazards[7].kind, HazardKind::FloorSpikes { pos: [4.0, 5.0, 6.0], yaw: 1.57, scale: 0.75 });
    }

    #[test]
    fn feat_extra_hazards_rejects_unsupported_giant_fireball_params() {
        let bad_speed: &str = r#"{"version":1,"hazards":[{"id":"gb","kind":"giant_fireball","map":"FireTemple","room":1,"can_be_used":true,"cannot_be_used_reason":null,"start":[0,10,0],"end":[8,10,0],"speed":12.0}]}"#;
        assert!(parse(bad_speed).unwrap_err().to_string().contains("speed must be 7.0"));
        let bad_cd: &str = r#"{"version":1,"hazards":[{"id":"gb","kind":"giant_fireball","map":"FireTemple","room":1,"can_be_used":true,"cannot_be_used_reason":null,"start":[0,10,0],"end":[8,10,0],"cooldown":60.0}]}"#;
        assert!(parse(bad_cd).unwrap_err().to_string().contains("cooldown must be 90.0"));
        let bad_slope: &str = r#"{"version":1,"hazards":[{"id":"gb","kind":"giant_fireball","map":"FireTemple","room":1,"can_be_used":true,"cannot_be_used_reason":null,"start":[0,10,0],"end":[8,12,0]}]}"#;
        assert!(parse(bad_slope).unwrap_err().to_string().contains("heights must be within 0.5m"));
    }

    #[test]
    fn feat_extra_hazards_rejects_bad_readiness_tuples_duplicates_and_two_volvagias() {
        let true_with_reason: &str = r#"{"version":1,"hazards":[{"id":"a","kind":"flame_wall","map":"FireTemple","can_be_used":true,"cannot_be_used_reason":"nope","pos":[0,0,0]}]}"#;
        assert!(parse(true_with_reason).unwrap_err().to_string().contains("must be null"));
        let false_with_null: &str = r#"{"version":1,"hazards":[{"id":"a","kind":"flame_wall","map":"FireTemple","can_be_used":false,"cannot_be_used_reason":null,"pos":[0,0,0]}]}"#;
        assert!(parse(false_with_null).unwrap_err().to_string().contains("non-empty string"));
        let false_with_empty: &str = r#"{"version":1,"hazards":[{"id":"a","kind":"flame_wall","map":"FireTemple","can_be_used":false,"cannot_be_used_reason":"  ","pos":[0,0,0]}]}"#;
        assert!(parse(false_with_empty).unwrap_err().to_string().contains("non-empty string"));
        let dup_id: &str = r#"{"version":1,"hazards":[{"id":"a","kind":"flame_wall","map":"FireTemple","can_be_used":true,"cannot_be_used_reason":null,"pos":[0,0,0]},{"id":"a","kind":"flame_wall","map":"FireTemple","can_be_used":true,"cannot_be_used_reason":null,"pos":[1,0,0]}]}"#;
        assert!(parse(dup_id).unwrap_err().to_string().contains("duplicate hazard id"));
        let two_volvagia: &str = r#"{"version":1,"hazards":[{"id":"v1","kind":"roaming_volvagia","map":"HyruleField_Adult","can_be_used":true,"cannot_be_used_reason":null,"center":[0,0,0]},{"id":"v2","kind":"roaming_volvagia","map":"HyruleField_Adult","can_be_used":true,"cannot_be_used_reason":null,"center":[10,0,0]}]}"#;
        assert!(parse(two_volvagia).unwrap_err().to_string().contains("at most one roaming_volvagia"));
        let valid_draft: &str = r#"{"version":1,"hazards":[{"id":"d1","kind":"sliding_spike","map":"SpiritTemple","room":0,"can_be_used":false,"cannot_be_used_reason":"untested draft","start":[0,0,0],"end":[4,0,0]}]}"#;
        let parsed: HazardData = parse(valid_draft).unwrap();
        assert_eq!(parsed.hazards.len(), 1);
        assert!(!parsed.hazards[0].can_be_used);
        assert_eq!(parsed.hazards[0].cannot_be_used_reason.as_deref(), Some("untested draft"));
    }

    #[test]
    fn feat_extra_hazards_select_is_deterministic_respects_pct_and_skips_unusable() {
        let d: &HazardData = data().unwrap();
        let usable_n: usize = d.hazards.iter().filter(|h| h.can_be_used).count();
        let total: usize = usable_n + 1;
        let off: Selection = select(d, 0, "seed-1");
        assert!(off.is_empty());
        assert_eq!(off.total, total);
        assert!(off.note().is_none());

        let half_a: Selection = select(d, 50, "seed-1");
        let half_b: Selection = select(d, 50, "seed-1");
        assert_eq!(half_a, half_b);
        let expected_half: usize = ((total as f64) * 0.5).round() as usize;
        assert_eq!(half_a.active_count(), expected_half);
        assert!(half_a.note().unwrap().starts_with(&format!("Extra hazards (50%): {expected_half} of {total} active")));

        let full: Selection = select(d, 100, "seed-1");
        assert_eq!(full.active_count(), total);
        assert_eq!(full.hazards.len(), usable_n);
        assert!(full.dmt_boulders);
        assert!(full.note().unwrap().starts_with(&format!("Extra hazards (100%): {total} of {total} active")));

        let mut mixed: HazardData = d.clone();
        mixed.hazards[0].can_be_used = false;
        mixed.hazards[0].cannot_be_used_reason = Some("draft".to_string());
        let picked: Selection = select(&mixed, 100, "seed-2");
        assert_eq!(picked.total, total - 1);
        assert_eq!(picked.hazards.len(), usable_n - 1);
        assert!(picked.hazards.iter().all(|h| h.id != mixed.hazards[0].id));
    }

    #[test]
    fn feat_extra_hazards_parses_and_validates_optional_playtest() {
        let with_pt: &str = r#"{"version":1,"hazards":[{"id":"fw1","kind":"flame_wall","map":"SpiritTemple","room":0,"can_be_used":true,"cannot_be_used_reason":null,"pos":[1,2,3],"playtest":{"pos":[4.5,2.5,9.0],"yaw":180.0}},{"id":"fw2","kind":"flame_wall","map":"SpiritTemple","room":0,"can_be_used":true,"cannot_be_used_reason":null,"pos":[1,2,3],"playtest":null}]}"#;
        let parsed: HazardData = parse(with_pt).unwrap();
        assert_eq!(parsed.hazards[0].playtest, Some(PlaytestSpot { pos: [4.5, 2.5, 9.0], yaw: 180.0 }));
        assert_eq!(parsed.hazards[1].playtest, None);

        let bad_extra: &str = r#"{"version":1,"hazards":[{"id":"fw1","kind":"flame_wall","map":"SpiritTemple","can_be_used":true,"cannot_be_used_reason":null,"pos":[1,2,3],"playtest":{"pos":[1,2,3],"yaw":0,"extra":1}}]}"#;
        assert!(parse(bad_extra).unwrap_err().to_string().contains("unknown playtest field"));

        let bad_pos: &str = r#"{"version":1,"hazards":[{"id":"fw1","kind":"flame_wall","map":"SpiritTemple","can_be_used":true,"cannot_be_used_reason":null,"pos":[1,2,3],"playtest":{"pos":[1,2],"yaw":0}}]}"#;
        assert!(parse(bad_pos).unwrap_err().to_string().contains("3 numbers"));

        let missing_yaw: &str = r#"{"version":1,"hazards":[{"id":"fw1","kind":"flame_wall","map":"SpiritTemple","can_be_used":true,"cannot_be_used_reason":null,"pos":[1,2,3],"playtest":{"pos":[1,2,3]}}]}"#;
        assert!(parse(missing_yaw).unwrap_err().to_string().contains("missing field yaw"));
    }
}
