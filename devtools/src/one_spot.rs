use ootrr_core::difficulty::ground::Ground;
use ootrr_core::enemy_rando::data::{self as ed, Anchor, Kind};
use ootrr_core::json::Json as J;

pub fn r3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

fn anchor_name(a: Anchor) -> &'static str {
    ed::ANCHORS.iter().find(|x| x.1 == a).map_or("floor", |x| x.0)
}

fn is_underwater_only(sp: Option<&J>) -> bool {
    let Some(offers) = sp.and_then(|s| s.get("offers")).and_then(J::as_arr) else {
        return false;
    };
    let mut has_uw: bool = false;
    for o in offers {
        match o.get("anchor").and_then(J::as_str) {
            Some("underwater") => has_uw = true,
            Some("floor" | "air" | "wall" | "ceiling") => return false,
            _ => {}
        }
    }
    has_uw
}

pub fn alt_spot_for(at: [f32; 3], g: Option<&Ground>, parent_spot: Option<&J>) -> J {
    let clear: f64 = g.map_or(1.5, |m| m.clear(at) as f64).max(0.25);
    let head: f64 = g
        .and_then(|m| {
            m.floors(at[0], at[2])
                .into_iter()
                .filter(|(y, _)| *y > at[1] + 0.5)
                .map(|(y, _)| (y - at[1]) as f64)
                .reduce(f64::min)
        })
        .unwrap_or(12.0)
        .max(0.5);
    let drop: f64 = g
        .and_then(|m| m.floor_near(at[0], at[1], at[2], 0.5, 30.0).map(|(y, _)| (at[1] - y).max(0.0) as f64))
        .unwrap_or(0.0);
    if is_underwater_only(parent_spot) {
        let offers: Vec<J> = vec![
            J::obj()
                .with("anchor", J::Str("underwater".to_string()))
                .with("clear_radius", J::Num(r3(clear)))
                .with("headroom", J::Num(r3(head))),
        ];
        let wd: J = parent_spot.and_then(|s| s.get("water_depth")).cloned().unwrap_or(J::Null);
        let hv: bool = parent_spot.and_then(|s| s.get("has_voids")).and_then(J::as_bool).unwrap_or(false);
        let wn: bool = parent_spot.and_then(|s| s.get("water_near")).and_then(J::as_bool).unwrap_or(true);
        return J::obj()
            .with("offers", J::Arr(offers))
            .with("floor_drop", J::Num(r3(drop)))
            .with("water_depth", wd)
            .with("nearest_open", J::Null)
            .with("has_voids", J::Bool(hv))
            .with("offers_from", J::Str("point".to_string()))
            .with("water_near", J::Bool(wn));
    }
    let offers: Vec<J> = vec![
        J::obj()
            .with("anchor", J::Str("floor".to_string()))
            .with("clear_radius", J::Num(r3(clear)))
            .with("headroom", J::Num(r3(head))),
        J::obj()
            .with("anchor", J::Str("air".to_string()))
            .with("clear_radius", J::Num(r3(clear)))
            .with("headroom", J::Num(r3(head))),
    ];
    J::obj()
        .with("offers", J::Arr(offers))
        .with("floor_drop", J::Num(r3(drop)))
        .with("water_depth", J::Null)
        .with("nearest_open", J::Null)
        .with("has_voids", J::Bool(false))
        .with("offers_from", J::Str("point".to_string()))
        .with("water_near", J::Bool(false))
}

pub fn floor_spot_at(at: [f32; 3], g: Option<&Ground>) -> J {
    alt_spot_for(at, g, None)
}

pub fn spot_for(k: &Kind, at: [f32; 3], g: Option<&Ground>) -> Option<J> {
    let clear: f64 = g.map_or(1.5, |m| m.clear(at) as f64).max(0.25);
    let head: f64 = g
        .and_then(|m| {
            m.floors(at[0], at[2])
                .into_iter()
                .filter(|(y, _)| *y > at[1] + 0.5)
                .map(|(y, _)| (y - at[1]) as f64)
                .reduce(f64::min)
        })
        .unwrap_or(12.0)
        .max(0.5);
    if let Some(n) = k.needs {
        if n.clear_radius.is_some_and(|r| clear + 1e-4 < r) || n.headroom.is_some_and(|h| head + 1e-4 < h) {
            return None;
        }
    }
    let drop: f64 = g
        .and_then(|m| m.floor_near(at[0], at[1], at[2], 0.5, 30.0).map(|(y, _)| (at[1] - y).max(0.0) as f64))
        .unwrap_or(0.0);
    let mut offers: Vec<J> = Vec::new();
    for a in &k.anchors {
        offers.push(
            J::obj()
                .with("anchor", J::Str(anchor_name(*a).to_string()))
                .with("clear_radius", J::Num(r3(clear)))
                .with("headroom", J::Num(r3(head))),
        );
    }
    if offers.is_empty() {
        offers.push(
            J::obj()
                .with("anchor", J::Str("floor".to_string()))
                .with("clear_radius", J::Num(r3(clear)))
                .with("headroom", J::Num(r3(head))),
        );
    }
    Some(
        J::obj()
            .with("offers", J::Arr(offers))
            .with("floor_drop", J::Num(r3(drop)))
            .with("water_depth", J::Null)
            .with("nearest_open", J::Null)
            .with("has_voids", J::Bool(false))
            .with("offers_from", J::Str("point".to_string()))
            .with("water_near", J::Bool(false)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spot_without_a_walk_mesh_is_the_standard_one_and_names_the_kinds_anchors() {
        let d: &ed::Data = ed::data().unwrap();
        let k: &Kind = d.kind("Enemy_Keese").unwrap();
        let s: J = spot_for(k, [0.0, 0.0, 0.0], None).unwrap();
        assert_eq!(s.get("offers_from").and_then(J::as_str), Some("point"));
        let offers: &[J] = s.get("offers").and_then(J::as_arr).unwrap();
        assert_eq!(offers.len(), k.anchors.len().max(1));
        assert_eq!(offers[0].get("clear_radius").and_then(J::as_f64), Some(1.5));
        assert_eq!(offers[0].get("headroom").and_then(J::as_f64), Some(12.0));
        assert_eq!(s.get("floor_drop").and_then(J::as_f64), Some(0.0));
    }

    #[test]
    fn floor_spot_at_offers_floor_and_air_and_underwater_parent_inherits_underwater() {
        let s: J = floor_spot_at([0.0, 0.0, 0.0], None);
        assert_eq!(s.get("offers_from").and_then(J::as_str), Some("point"));
        let offers: &[J] = s.get("offers").and_then(J::as_arr).unwrap();
        assert_eq!(offers.len(), 2);
        assert_eq!(offers[0].get("anchor").and_then(J::as_str), Some("floor"));
        assert_eq!(offers[1].get("anchor").and_then(J::as_str), Some("air"));

        let uw_parent: J = J::obj()
            .with("offers", J::Arr(vec![J::obj().with("anchor", J::Str("underwater".to_string()))]))
            .with("water_near", J::Bool(true));
        let uw: J = alt_spot_for([0.0, 0.0, 0.0], None, Some(&uw_parent));
        let uw_offers: &[J] = uw.get("offers").and_then(J::as_arr).unwrap();
        assert_eq!(uw_offers.len(), 1);
        assert_eq!(uw_offers[0].get("anchor").and_then(J::as_str), Some("underwater"));
        assert_eq!(uw.get("water_near").and_then(J::as_bool), Some(true));
    }
}
