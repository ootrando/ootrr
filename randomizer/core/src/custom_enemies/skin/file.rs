use ootrr_game::tex::parts::{self as pt, Part};
use crate::error::{Error as E, Res};
use crate::json::{self, Json};

use super::{allowed, is_skin};

pub const JSON: &str = include_str!("../../../../../data/custom_enemy_skins.json");
pub const FORMAT: i64 = 1;
pub const MAX_GLOW: f64 = 40.0;
pub const NAME_LEN: usize = 40;
const WHO: &str = "custom enemy skins";
const FIELDS: [&str; 3] = ["name", "skins", "glow"];
const TOP: [&str; 2] = ["format", "enemies"];

pub struct Recolour {
    pub class: String,
    pub name: String,
    pub skins: Vec<(String, Vec<Part>)>,
    pub glow: Vec<(String, f32)>,
}

pub fn bad(class: &str, why: &str) -> E {
    E::Msg(format!("{WHO}: {class}: {why}."))
}

fn skins(class: &str, j: Option<&Json>) -> Res<Vec<(String, Vec<Part>)>> {
    let Some(s) = j else { return Ok(Vec::new()) };
    let o: &[(String, Json)] = s.as_obj().ok_or_else(|| bad(class, "skins must map texture names to lists of parts"))?;
    let mut out: Vec<(String, Vec<Part>)> = Vec::new();
    for (t, ps) in o {
        if !is_skin(t) {
            return Err(bad(class, &format!("{t} is not the name of a skin or glow picture")));
        }
        let parts: Vec<Part> = pt::list(Some(ps)).and_then(|p| pt::ready(&p).map(|_| p)).map_err(|w| bad(class, &format!("{t}, {w}")))?;
        if parts.is_empty() {
            return Err(bad(class, &format!("{t} has no part")));
        }
        out.push((t.clone(), parts));
    }
    Ok(out)
}

fn glow(class: &str, j: Option<&Json>) -> Res<Vec<(String, f32)>> {
    let Some(g) = j else { return Ok(Vec::new()) };
    let o: &[(String, Json)] = g.as_obj().ok_or_else(|| bad(class, "glow must map material names to strengths"))?;
    let mut out: Vec<(String, f32)> = Vec::new();
    for (m, v) in o {
        let n: f64 = v.as_f64().filter(|n| n.is_finite() && (0.0..=MAX_GLOW).contains(n)).ok_or_else(|| bad(class, &format!("the glow of {m} must be a number from 0 to {MAX_GLOW}")))?;
        out.push((m.clone(), n as f32));
    }
    Ok(out)
}

fn one(class: &str, j: &Json) -> Res<Recolour> {
    allowed(class).map_err(|w| E::Msg(format!("{WHO}: {w}")))?;
    let o: &[(String, Json)] = j.as_obj().ok_or_else(|| bad(class, "the entry must be an object"))?;
    if let Some((k, _)) = o.iter().find(|(k, _)| !FIELDS.contains(&k.as_str())) {
        return Err(bad(class, &format!("{k} is not a field of an entry")));
    }
    let name: String = j.get("name").and_then(Json::as_str).filter(|s| !s.trim().is_empty()).ok_or_else(|| bad(class, "the entry needs a name"))?.to_string();
    if name.chars().count() > NAME_LEN || name.chars().any(char::is_control) {
        return Err(bad(class, &format!("the name must be at most {NAME_LEN} characters with no control character")));
    }
    let r: Recolour = Recolour { class: class.to_string(), name, skins: skins(class, j.get("skins"))?, glow: glow(class, j.get("glow"))? };
    if r.skins.is_empty() && r.glow.is_empty() {
        return Err(bad(class, "the entry changes no skin and no glow"));
    }
    Ok(r)
}

pub fn parse(t: &str) -> Res<Vec<Recolour>> {
    let j: Json = json::parse(t)?;
    let top: &[(String, Json)] = j.as_obj().ok_or_else(|| E::Msg(format!("{WHO}: the file must hold an object")))?;
    if let Some((k, _)) = top.iter().find(|(k, _)| !TOP.contains(&k.as_str())) {
        return Err(E::Msg(format!("{WHO}: {k} is not a field of the file")));
    }
    if j.get("format").and_then(Json::as_i64) != Some(FORMAT) {
        return Err(E::Msg(format!("{WHO}: the file is not of format {FORMAT}, the only one this build reads")));
    }
    let es: &[(String, Json)] = j.get("enemies").and_then(Json::as_obj).ok_or_else(|| E::Msg(format!("{WHO}: the file has no enemies object")))?;
    let mut out: Vec<Recolour> = Vec::new();
    for (class, e) in es {
        out.push(one(class, e)?);
    }
    Ok(out)
}

pub fn load() -> Res<Vec<Recolour>> {
    parse(JSON)
}
