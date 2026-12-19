use std::collections::HashMap as Map;
use std::sync::OnceLock as Once;

use crate::error::{Error as E, Res};
use crate::json::{self as js, Json as J};

const POINTS: &str = include_str!("../../../../data/enemy_points.json");
const POINTS_FILE: &str = "data/enemy_points.json";
const ROOF_RANGE: f64 = 30.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub drop: Option<f64>,
    pub head: Option<f64>,
    pub up: Option<f64>,
}

impl Point {
    pub fn roof(&self) -> f64 {
        let up: Option<f64> = match (self.drop, self.head) {
            (Some(d), Some(h)) if d < 0.0 => (h < ROOF_RANGE).then_some(h - d),
            _ => self.up,
        };
        up.unwrap_or(f64::INFINITY)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Front {
    pub x: f64,
    pub z: f64,
    pub room: Point,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub map: String,
    pub spot: Point,
    pub wall: bool,
    pub front: Option<Front>,
}

fn bad(w: &str, what: &str) -> E {
    E::Msg(format!("enemy points: {POINTS_FILE}: {w}: {what}"))
}

fn nums<const N: usize>(v: &J, w: &str) -> Res<[Option<f64>; N]> {
    let a: &[J] = v.as_arr().filter(|a| a.len() == N).ok_or_else(|| bad(w, &format!("not an array of {N} values")))?;
    let mut out: [Option<f64>; N] = [None; N];
    for (o, v) in out.iter_mut().zip(a).filter(|(_, v)| **v != J::Null) {
        *o = Some(v.as_f64().ok_or_else(|| bad(w, "a value is not a number or null"))?);
    }
    Ok(out)
}

fn front(v: &J, w: &str) -> Res<Front> {
    let [Some(x), Some(z), drop, head, up] = nums(v, w)? else {
        return Err(bad(w, "front has no x or no z"));
    };
    Ok(Front { x, z, room: Point { drop, head, up } })
}

fn parse(text: &str) -> Res<Map<String, Row>> {
    let j: J = js::parse(text).map_err(|e| E::Msg(format!("enemy points: {POINTS_FILE}: {e}")))?;
    let rows: &[(String, J)] = j.as_obj().ok_or_else(|| bad("the top level", "is not an object"))?;
    let mut out: Map<String, Row> = Map::with_capacity(rows.len());
    for (id, r) in rows {
        let map: String = r.get("map").and_then(J::as_str).filter(|m| !m.is_empty()).ok_or_else(|| bad(id, "map is missing or empty"))?.to_string();
        let [drop, head, up] = nums(r.get("spot").ok_or_else(|| bad(id, "spot is missing"))?, id)?;
        let wall: Option<&J> = r.get("front");
        let front: Option<Front> = wall.filter(|v| **v != J::Null).map(|v| front(v, id)).transpose()?;
        out.insert(id.clone(), Row { map, spot: Point { drop, head, up }, wall: wall.is_some(), front });
    }
    Ok(out)
}

pub fn points() -> Res<&'static Map<String, Row>> {
    static P: Once<Result<Map<String, Row>, String>> = Once::new();
    P.get_or_init(|| parse(POINTS).map_err(|e| e.to_string())).as_ref().map_err(|e| E::Msg(e.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemy_rando::data::data;
    use std::collections::BTreeSet as Set;

    #[test]
    fn every_swappable_placement_has_a_row_and_no_row_is_without_one() {
        let want: Set<&String> = data().unwrap().placements.iter().filter(|x| x.can_be_swapped).map(|x| &x.id).collect();
        let have: Set<&String> = points().unwrap().keys().collect();
        let (missing, extra): (Vec<&&String>, Vec<&&String>) = (want.difference(&have).collect(), have.difference(&want).collect());
        assert!(
            missing.is_empty() && extra.is_empty(),
            "{POINTS_FILE} needs one row per placement with can_be_swapped true, with its floor and ceiling measured by `ootrr-devtools ray` (CONTRIBUTING.md, Enemy data): no row for {missing:?}; a row and no swappable placement for {extra:?}"
        );
        println!("ROWS {} swappable placements, {} rows", want.len(), have.len());
    }

    #[test]
    fn a_floor_is_measured_with_its_headroom_or_not_at_all() {
        let rows: &Map<String, Row> = points().unwrap();
        for (id, r) in rows {
            for q in std::iter::once(&r.spot).chain(r.front.as_ref().map(|f| &f.room)) {
                assert_eq!(q.drop.is_some(), q.head.is_some(), "{id}: {q:?}");
            }
        }
        assert!(rows.values().any(|r| r.spot.drop.is_none()));
    }

    #[test]
    fn the_royal_family_tomb_spot_has_the_measured_room_over_it_and_drop_under_it() {
        let r: &Row = &points().unwrap()["9b68efc6a861c030"];
        assert_eq!((r.map.as_str(), r.spot.up, r.spot.drop), ("Graveyard_Child", Some(0.27), Some(2.44)));
    }

    #[test]
    fn a_malformed_file_is_refused_by_name() {
        let ok: &str = r#"{"a":{"map":"M","spot":[0,2,null],"front":[1,2,0,3,null]},"b":{"map":"M","spot":[null,null,4],"front":null},"c":{"map":"M","spot":[1,2,1]}}"#;
        let r: Map<String, Row> = parse(ok).unwrap();
        assert_eq!(r["a"].spot, Point { drop: Some(0.0), head: Some(2.0), up: None });
        assert_eq!(r["a"].front, Some(Front { x: 1.0, z: 2.0, room: Point { drop: Some(0.0), head: Some(3.0), up: None } }));
        assert_eq!(["a", "b", "c"].map(|i| (r[i].wall, r[i].front.is_some())), [(true, true), (true, false), (false, false)]);
        for (from, to, why) in [
            ("[0,2,null]", "[0,2]", "a: not an array of 3 values"),
            ("[0,2,null]", "[\"a\",2,null]", "a: a value is not a number or null"),
            ("[1,2,0,3,null]", "[1,2,0,3]", "a: not an array of 5 values"),
            ("[1,2,0,3,null]", "[1,null,0,3,null]", "a: front has no x or no z"),
            (r#""map":"M""#, r#""map":"""#, "a: map is missing or empty"),
            (r#""spot""#, r#""spots""#, "a: spot is missing"),
            (r#""b""#, r#""a""#, "duplicate key \"a\" in the object at byte 0"),
        ] {
            let e: String = parse(&ok.replacen(from, to, 1)).unwrap_err().to_string();
            assert!(e.contains(POINTS_FILE) && e.ends_with(why), "{to}: {e}");
        }
    }
}
