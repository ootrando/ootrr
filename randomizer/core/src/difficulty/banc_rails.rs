use crate::byml::{Byml, Node};
use crate::difficulty::ambush::fresh;
use crate::error::Res;
use crate::flow_locations::dict_id;
use crate::qol::Have;
use crate::romfs::Romfs;
use crate::staging::{Out, BANC_DICT};
use crate::zs;

pub const GUIDE: &str = "Guide";

pub fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).hypot(a[2] - b[2]).hypot(a[1] - b[1])
}

pub fn arr(p: [f32; 3]) -> Node {
    Node::Arr(p.iter().map(|v| Node::F32(*v)).collect())
}

pub fn point(h: u64, p: [f32; 3], prev: Option<f32>, next: Option<f32>) -> Node {
    let mut m: Vec<(String, Node)> = vec![("Gyaml".to_string(), Node::Str(GUIDE.to_string())), ("Hash".to_string(), Node::U64(h))];
    if let Some(n) = next {
        m.push(("NextDistance".to_string(), Node::F32(n)));
    }
    if let Some(n) = prev {
        m.push(("PrevDistance".to_string(), Node::F32(n)));
    }
    m.push(("Translate".to_string(), arr(p)));
    Node::Map(m)
}

pub fn build_rail(pts: &[[f32; 3]], closed: bool, next_hash: &mut impl FnMut() -> u64) -> (u64, Node) {
    let hash: u64 = next_hash();
    let n: usize = pts.len();
    let mut legs: Vec<f32> = pts.windows(2).map(|w| dist(w[0], w[1])).collect();
    if closed && n >= 2 {
        legs.push(dist(pts[n - 1], pts[0]));
    }
    let out_pts: Vec<Node> = pts
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let prev: Option<f32> = if closed && n >= 2 { Some(legs[(i + n - 1) % n]) } else { i.checked_sub(1).map(|j| legs[j]) };
            let next: Option<f32> = if closed && n >= 2 { Some(legs[i]) } else { legs.get(i).copied() };
            point(next_hash(), *p, prev, next)
        })
        .collect();
    let rail: Node = Node::Map(vec![
        ("Gyaml".to_string(), Node::Str(GUIDE.to_string())),
        ("Hash".to_string(), Node::U64(hash)),
        ("IsClosed".to_string(), Node::Bool(closed)),
        ("Name".to_string(), Node::Str(GUIDE.to_string())),
        ("Points".to_string(), Node::Arr(out_pts)),
    ]);
    (hash, rail)
}

pub fn ellipse_points(center: [f32; 3], rx: f32, rz: f32, yaw: f32, count: usize) -> Vec<[f32; 3]> {
    let (sy, cy): (f32, f32) = yaw.sin_cos();
    (0..count)
        .map(|i| {
            let t: f32 = std::f32::consts::TAU * (i as f32) / (count as f32);
            let lx: f32 = rx * t.cos();
            let lz: f32 = rz * t.sin();
            [center[0] + lx * cy + lz * sy, center[1], center[2] - lx * sy + lz * cy]
        })
        .collect()
}

pub fn attach_only(a: &mut Node, rail: u64) {
    let r: Node = Node::Map(vec![("Dst".to_string(), Node::U64(rail)), ("Gyaml".to_string(), Node::Str("Reference".to_string())), ("Name".to_string(), Node::Str("Reference".to_string()))]);
    a.set("Rails", Node::Arr(vec![r]));
}

pub fn attach(a: &mut Node, rail: u64, yaw: f32) {
    attach_only(a, rail);
    a.set("Rotate", arr([0.0, yaw, 0.0]));
}

pub fn add(root: &mut Node, rails: Vec<Node>) {
    if let Some(Node::Arr(a)) = root.get_mut("Rails") {
        a.extend(rails);
    } else {
        root.set("Rails", Node::Arr(rails));
    }
}

pub fn reference(src: u64, dst: u64) -> Node {
    let mut l: Node = Node::Map(Vec::new());
    l.set("Dst", Node::U64(dst));
    l.set("Gyaml", Node::Str("Reference".to_string()));
    l.set("Name", Node::Str("Reference".to_string()));
    l.set("Src", Node::U64(src));
    l
}

pub fn pick_hash(raws: &[&[u8]], taken: &mut Vec<u64>, seed: &str) -> u64 {
    let mut n: u32 = 0;
    loop {
        let h: u64 = fresh(raws, &format!("{seed} {n}"));
        if !taken.contains(&h) {
            taken.push(h);
            return h;
        }
        n += 1;
    }
}

pub fn edit_static(rf: &mut Romfs, have: Have, static_path: &str, f: impl FnOnce(&mut Byml, &[&[u8]]) -> Res<()>) -> Res<Out> {
    let z: Vec<u8> = match have(static_path) {
        Some(b) => b,
        None => rf.read(static_path)?,
    };
    let dict: u32 = dict_id(&z).unwrap_or(BANC_DICT);
    let raw: Vec<u8> = rf.zs.decompress(&z)?;
    let dynamic: String = static_path.replace("_Static.", "_Dynamic.");
    let land: Vec<u8> = match have(&dynamic) {
        Some(b) => rf.zs.decompress(&b)?,
        None => rf.zs.decompress(&rf.read(&dynamic)?)?,
    };
    let mut y: Byml = Byml::parse(&raw)?;
    f(&mut y, &[&raw, &land])?;
    let bytes: Vec<u8> = y.write()?;
    Ok(Out { path: static_path.to_string(), old: raw.len(), new: bytes.len(), z: zs::compress_raw(&bytes, Some(dict))? })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feat_banc_rails_builds_open_and_closed_elliptical_rails() {
        let mut h: u64 = 100;
        let mut next_id = || -> u64 {
            h += 1;
            h
        };
        let (rh, open): (u64, Node) = build_rail(&[[0.0, 1.0, 0.0], [5.0, 1.0, 0.0]], false, &mut next_id);
        assert_eq!(rh, 101);
        assert_eq!(open.get("IsClosed"), Some(&Node::Bool(false)));
        let opts: &[Node] = open.get("Points").and_then(|p| p.as_arr()).unwrap();
        assert_eq!(opts.len(), 2);
        assert_eq!(opts[0].get("NextDistance"), Some(&Node::F32(5.0)));
        assert!(opts[0].get("PrevDistance").is_none());
        assert_eq!(opts[1].get("PrevDistance"), Some(&Node::F32(5.0)));
        assert!(opts[1].get("NextDistance").is_none());

        let oval_pts: Vec<[f32; 3]> = ellipse_points([10.0, 2.0, -5.0], 4.0, 2.0, 0.0, 16);
        assert_eq!(oval_pts.len(), 16);
        assert!((oval_pts[0][0] - 14.0).abs() < 1e-4 && (oval_pts[0][2] - -5.0).abs() < 1e-4);
        assert!((oval_pts[4][0] - 10.0).abs() < 1e-4 && (oval_pts[4][2] - -3.0).abs() < 1e-4);
        let (_, closed): (u64, Node) = build_rail(&oval_pts, true, &mut next_id);
        assert_eq!(closed.get("IsClosed"), Some(&Node::Bool(true)));
        let cpts: &[Node] = closed.get("Points").and_then(|p| p.as_arr()).unwrap();
        assert_eq!(cpts.len(), 16);
        assert!(cpts.iter().all(|p| p.get("NextDistance").is_some() && p.get("PrevDistance").is_some()));
    }
}
