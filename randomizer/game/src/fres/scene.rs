use crate::byml::Node;
use crate::error::{Error as E, Res};
use crate::fres::bin::{f32_at, get, name, ptr_at, put_f32, u16_at, u32_at};
use crate::fres::curve::{self, eval, fit, rewrite_curve, Key};

pub const ROOT: &str = "Root";
pub const LOCATOR: &str = "Dm_Locator";
const CLIP: usize = 0x50;
const BONE: usize = 0x38;
const SHOT: usize = 0x60;
const POSE: [u32; 6] = [0x10, 0x14, 0x18, 0x20, 0x24, 0x28];
const VIEW: [u32; 8] = [0x10, 0x14, 0x18, 0x1c, 0x20, 0x24, 0x0c, 0x28];
const TOL: f64 = 0.002;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub pos: [f64; 3],
    pub rot: [f64; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub pos: [f64; 3],
    pub look: [f64; 3],
    pub fov: f64,
    pub twist: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Flight {
    pub owl: Vec<Pose>,
    pub link: Vec<Pose>,
    pub camera: Vec<View>,
}

#[derive(Clone, Debug)]
pub struct Channel {
    pub base: f64,
    pub rest: usize,
    pub at: Option<usize>,
    pub keys: Vec<Key>,
}

#[derive(Clone, Debug)]
pub struct Track<const N: usize> {
    pub last: u32,
    pub channels: [Channel; N],
}

impl Channel {
    pub fn eval(&self, f: f32) -> f64 {
        if self.at.is_some() { eval(&self.keys, f) } else { self.base }
    }
}

fn channels<const N: usize>(b: &[u8], curves: usize, n: usize, want: [u32; N], rest: [usize; N]) -> Res<[Channel; N]> {
    let mut out: [Channel; N] = rest.map(|o| Channel { base: 0.0, rest: o, at: None, keys: Vec::new() });
    for c in &mut out {
        c.base = f64::from(f32_at(b, c.rest)?);
    }
    for i in 0..n {
        let at: usize = curves + i * curve::SIZE;
        let t: u32 = u32_at(b, at + 0x14)?;
        if let Some(j) = want.iter().position(|w| *w == t) {
            out[j].keys = curve::read(b, at)?.keys;
            out[j].at = Some(at);
        }
    }
    Ok(out)
}

fn array(b: &[u8], ptr: usize, count: usize, size: usize, magic: &[u8; 4]) -> Res<Vec<usize>> {
    let n: usize = usize::from(u16_at(b, count)?);
    if get::<4>(b, 0)? != *b"FRES" || n == 0 {
        return Err(E::Format("fres scene: the file has no animation of this kind"));
    }
    let at: usize = ptr_at(b, ptr)?;
    let all: Vec<usize> = (0..n).map(|i| at + i * size).collect();
    for o in &all {
        if get::<4>(b, *o)? != *magic {
            return Err(E::Format("fres scene: an animation header is missing"));
        }
    }
    Ok(all)
}

fn clips(b: &[u8]) -> Res<Vec<usize>> {
    array(b, 0x58, 0xe2, CLIP, b"FSKA")
}

fn shots(b: &[u8]) -> Res<Vec<usize>> {
    array(b, 0x98, 0xea, SHOT, b"FSCN")
}

fn nth(all: &[usize], i: usize) -> Res<usize> {
    all.get(i).copied().ok_or_else(|| E::Msg(format!("fres scene: there is no animation {i}, the file has {}", all.len())))
}

pub fn clip_names(b: &[u8]) -> Res<Vec<String>> {
    clips(b)?.iter().map(|o| name(b, ptr_at(b, o + 8)?)).collect()
}

pub fn shot_names(b: &[u8]) -> Res<Vec<String>> {
    shots(b)?.iter().map(|o| name(b, ptr_at(b, o + 8)?)).collect()
}

fn bones(b: &[u8], clip: usize) -> Res<Vec<usize>> {
    let o: usize = nth(&clips(b)?, clip)?;
    let at: usize = ptr_at(b, o + 0x28)?;
    Ok((0..usize::from(u16_at(b, o + 0x4c)?)).map(|i| at + i * BONE).collect())
}

pub fn bone_track(b: &[u8], clip: usize, bone: &str) -> Res<Track<6>> {
    let last: u32 = u32_at(b, nth(&clips(b)?, clip)? + 0x40)?;
    if last > 100_000 {
        return Err(E::Format("fres scene: the animation is too long"));
    }
    for o in bones(b, clip)? {
        if name(b, ptr_at(b, o)?)? != bone {
            continue;
        }
        let bfl: u32 = u32_at(b, o + 0x28)?;
        if bfl & 0x38 != 0x38 || (bfl >> 20) & 7 != 0 || get::<1>(b, o + 0x2f)?[0] != 7 {
            return Err(E::Format("fres scene: the bone has no full rest pose"));
        }
        let p: usize = ptr_at(b, o + 0x10)?;
        let n: usize = usize::from(get::<1>(b, o + 0x2e)?[0]);
        let at: usize = if n == 0 { 0 } else { ptr_at(b, o + 8)? };
        return Ok(Track { last, channels: channels(b, at, n, POSE, [7, 8, 9, 3, 4, 5].map(|i| p + 4 * i))? });
    }
    Err(E::Msg(format!("fres scene: the animation has no bone {bone}")))
}

pub fn camera_track(b: &[u8], shot: usize) -> Res<Track<8>> {
    let o: usize = nth(&shots(b)?, shot)?;
    let c: usize = ptr_at(b, o + 0x18)?;
    if get::<4>(b, c)? != *b"FCAM" || u32_at(b, c + 4)? & 0x100 != 0 {
        return Err(E::Format("fres scene: a shot has no camera"));
    }
    let last: u32 = u32_at(b, c + 0x30)?;
    if last > 100_000 {
        return Err(E::Format("fres scene: the animation is too long"));
    }
    let p: usize = ptr_at(b, c + 0x18)?;
    let n: usize = usize::from(u16_at(b, c + 0x3a)?);
    let at: usize = if n == 0 { 0 } else { ptr_at(b, c + 0x10)? };
    Ok(Track { last, channels: channels(b, at, n, VIEW, VIEW.map(|t| p + t as usize))? })
}

fn shift(v: [f64; 3], anchor: [f32; 3], by: f64) -> [f64; 3] {
    [0, 1, 2].map(|i| v[i] + by * f64::from(anchor[i]))
}

pub fn pose(t: &Track<6>, anchor: [f32; 3], f: f32) -> Pose {
    let v: [f64; 6] = [0, 1, 2, 3, 4, 5].map(|i| t.channels[i].eval(f));
    Pose { pos: shift([v[0], v[1], v[2]], anchor, 1.0), rot: [v[3], v[4], v[5]] }
}

pub fn view(t: &Track<8>, anchor: [f32; 3], f: f32) -> View {
    let v: [f64; 8] = [0, 1, 2, 3, 4, 5, 6, 7].map(|i| t.channels[i].eval(f));
    View { pos: shift([v[0], v[1], v[2]], anchor, 1.0), look: shift([v[3], v[4], v[5]], anchor, 1.0), fov: v[6], twist: v[7] }
}

pub fn poses(b: &[u8], clip: usize, bone: &str, anchor: [f32; 3]) -> Res<Vec<Pose>> {
    let t: Track<6> = bone_track(b, clip, bone)?;
    Ok((0..=t.last).map(|f| pose(&t, anchor, f as f32)).collect())
}

pub fn views(b: &[u8], shot: usize, anchor: [f32; 3]) -> Res<Vec<View>> {
    let t: Track<8> = camera_track(b, shot)?;
    Ok((0..=t.last).map(|f| view(&t, anchor, f as f32)).collect())
}

pub fn flight(owl: &[u8], link: &[u8], camera: &[u8], anchor: [f32; 3]) -> Res<Flight> {
    let out: Flight = Flight { owl: poses(owl, 0, ROOT, anchor)?, link: poses(link, 0, ROOT, anchor)?, camera: views(camera, 0, anchor)? };
    if out.owl.len() != out.link.len() || out.owl.len() != out.camera.len() {
        return Err(E::Format("fres scene: the owl, Link and the camera run for different times"));
    }
    Ok(out)
}

fn store<const N: usize>(b: &mut [u8], t: &Track<N>, v: &[[f64; N]]) -> Res<()> {
    if usize::try_from(t.last).ok().and_then(|n| n.checked_add(1)) != Some(v.len()) {
        return Err(E::Msg(format!("fres scene: {} frames given for an animation of {}", v.len(), u64::from(t.last) + 1)));
    }
    for (i, c) in t.channels.iter().enumerate() {
        let line: Vec<f64> = v.iter().map(|x| x[i]).collect();
        match c.at {
            Some(at) => rewrite_curve(b, at, &fit(&line, c.keys.len(), TOL)?)?,
            None if line.iter().any(|x| (x - line[0]).abs() > 1e-4) => return Err(E::Format("fres scene: a value moves that the animation keeps still")),
            None if (line[0] - c.base).abs() > 1e-4 => put_f32(b, c.rest, line[0] as f32)?,
            None => {}
        }
    }
    Ok(())
}

pub fn write_poses(b: &mut [u8], clip: usize, bone: &str, anchor: [f32; 3], v: &[Pose]) -> Res<()> {
    let t: Track<6> = bone_track(b, clip, bone)?;
    let rows: Vec<[f64; 6]> = v
        .iter()
        .map(|p| {
            let q: [f64; 3] = shift(p.pos, anchor, -1.0);
            [q[0], q[1], q[2], p.rot[0], p.rot[1], p.rot[2]]
        })
        .collect();
    store(b, &t, &rows)
}

pub fn write_views(b: &mut [u8], shot: usize, anchor: [f32; 3], v: &[View]) -> Res<()> {
    let t: Track<8> = camera_track(b, shot)?;
    let rows: Vec<[f64; 8]> = v
        .iter()
        .map(|c| {
            let (p, l): ([f64; 3], [f64; 3]) = (shift(c.pos, anchor, -1.0), shift(c.look, anchor, -1.0));
            [p[0], p[1], p[2], l[0], l[1], l[2], c.fov, c.twist]
        })
        .collect();
    store(b, &t, &rows)
}

pub fn write_flight(owl: &mut [u8], link: &mut [u8], camera: &mut [u8], anchor: [f32; 3], v: &Flight) -> Res<()> {
    write_poses(owl, 0, ROOT, anchor, &v.owl)?;
    write_poses(link, 0, ROOT, anchor, &v.link)?;
    write_views(camera, 0, anchor, &v.camera)
}

pub fn vec3(n: &Node) -> Option<[f32; 3]> {
    let one = |k: &str| match n.get(k) {
        Some(Node::F32(v)) => Some(*v),
        _ => None,
    };
    Some([one("X")?, one("Y")?, one("Z")?])
}

pub fn anchor(setting: &Node) -> Res<[f32; 3]> {
    setting.get("EventBaseWorldPos").and_then(vec3).ok_or(E::Format("fres scene: the event has no base position"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bfevfl::{Bf, Val};
    use crate::byml::Byml;
    use crate::fres::bin::put16;
    use crate::fres::path;
    use crate::romfs::Romfs;
    use std::path::PathBuf as PB;

    struct Files {
        owl: Vec<u8>,
        link: Vec<u8>,
        camera: Vec<u8>,
        anchor: [f32; 3],
    }

    fn game() -> Option<Romfs> {
        let p: PB = crate::test_romfs::path();
        p.is_dir().then(|| Romfs::open(&p).unwrap())
    }

    fn base(rf: &mut Romfs, e: &str) -> [f32; 3] {
        let y: Byml = Byml::parse(&rf.read(&format!("Event/EventSetting/EventSettingComponent/GameEventBaseSetting/{e}.game__event__GameEventBaseSetting.bgyml")).unwrap()).unwrap();
        anchor(&y.root).unwrap()
    }

    fn load(rf: &mut Romfs, e: &str) -> Files {
        Files {
            owl: rf.read_zs(&format!("Model/{e}_Npc_U_Kaepora.anim.bfres.zs")).unwrap(),
            link: rf.read_zs(&format!("Model/{e}_Player_Child.anim.bfres.zs")).unwrap(),
            camera: rf.read_zs(&format!("CameraAnimation/{e}.camera.bfres.zs")).unwrap(),
            anchor: base(rf, e),
        }
    }

    fn gap(a: [f64; 3], b: [f64; 3]) -> f64 {
        [0, 1, 2].map(|i| (a[i] - b[i]).abs()).into_iter().fold(0.0, f64::max)
    }

    fn row(n: &Node, e: &str) -> Option<Node> {
        n.as_arr()?.iter().find(|r| r.get("__RowId").and_then(Node::as_str).is_some_and(|s| s.contains(e))).cloned()
    }

    #[test]
    fn both_exits_end_where_the_game_recorded_its_camera() {
        let Some(mut rf) = game() else { return };
        let y: Byml = rf.read_byml("RSDB/GameAnalyzedEventInfo.Product.111.rstbl.byml.zs").unwrap();
        for (e, last, start, end) in [
            ("Dm_DeathMtTrail_0030", 1099usize, [0.38, 209.94, -131.52], [-74.31, 111.70, 114.28]),
            ("Dm_LakeHrl_0010", 1399, [-202.06, 141.10, 457.87], [-200.03, 180.77, 421.12]),
        ] {
            let f: Files = load(&mut rf, e);
            let v: Flight = flight(&f.owl, &f.link, &f.camera, f.anchor).unwrap();
            assert!(v.owl.len() > last);
            assert!(gap(v.owl[0].pos, start) < 0.02 && gap(v.owl[v.owl.len() - 1].pos, end) < 0.02, "{e}: {:?} {:?}", v.owl[0].pos, v.owl[v.owl.len() - 1].pos);
            let r: Node = row(&y.root, e).unwrap();
            let info: &Node = r.get("RecordedCameraInfoLastFrame").unwrap();
            let read = |k: &str| vec3(info.get(k).unwrap_or_else(|| panic!("{info:?}"))).unwrap().map(f64::from);
            let c: &View = &v.camera[last];
            let (p, l): (f64, f64) = (gap(c.pos, read("CameraPos")), gap(c.look, read("CameraAt")));
            println!("{e}: camera {p:.6}, look-at {l:.6}");
            assert!(p < 0.001 && l < 0.001, "{e}: {p} {l}");
        }
    }

    #[test]
    fn the_market_landing_puts_link_where_the_flow_warps_him() {
        let Some(mut rf) = game() else { return };
        let bf: Bf = Bf::parse(&rf.read_zs("Event/EventFlow/Dm_LakeHrl_0011.bfevfl.zs").unwrap()).unwrap();
        let floats = |v: Option<&Val>| match v {
            Some(Val::Floats(f)) => [f[0], f[1], f[2]],
            v => panic!("{v:?}"),
        };
        let spot = |s: &str| floats(bf.flows[0].actors.iter().find(|a| a.sub == s).unwrap().params.as_ref().unwrap().get("Position"));
        let b: Vec<u8> = rf.read_zs("Model/Dm_LakeHrl_0011_Dm_Locator.anim.bfres.zs").unwrap();
        assert_eq!(clip_names(&b).unwrap(), ["C01-Dm_Locator-A-0", "C01-Dm_Locator-B-0", "C02-Dm_Locator-A-0"]);
        let link: Vec<Pose> = poses(&b, 1, LOCATOR, spot("Pos_Player")).unwrap();
        let warp: [f32; 3] = bf.flows[0]
            .events
            .iter()
            .filter_map(|e| e.kind.params())
            .find(|p| p.get("YAngle").is_some() && p.get("ASCommand") == Some(&Val::Str("EvtWait".to_string())) && p.get("UseDemoWait") == Some(&Val::Bool(0x8000_0001)))
            .map(|p| floats(p.get("Position")))
            .unwrap();
        let e: f64 = gap(link[120].pos, warp.map(f64::from));
        println!("0011: Link ends {e:.4} from {warp:?}");
        assert!(e < 0.1, "{e} {warp:?}");
        let owl: Vec<Pose> = poses(&b, 0, LOCATOR, spot("Pos_Kaepora")).unwrap();
        assert!(gap(owl[0].pos, [1.30, 155.81, 105.24]) < 0.01 && gap(owl[120].pos, [1.24, 156.43, 87.44]) < 0.02);
        assert_eq!(views(&rf.read_zs("CameraAnimation/Dm_LakeHrl_0011.camera.bfres.zs").unwrap(), 1, [0.0; 3]).unwrap().len(), 297);
    }

    #[test]
    fn the_kakariko_landing_reads_from_its_locator() {
        let Some(mut rf) = game() else { return };
        let at: [f32; 3] = base(&mut rf, "Dm_DeathMtTrail_0035");
        let b: Vec<u8> = rf.read_zs("Model/Dm_DeathMtTrail_0035_Dm_Locator.anim.bfres.zs").unwrap();
        let owl: Vec<Pose> = poses(&b, 0, LOCATOR, at).unwrap();
        let link: Vec<Pose> = poses(&b, 1, LOCATOR, at).unwrap();
        assert_eq!((owl.len(), link.len()), (121, 121));
        assert!(gap(owl[0].pos, [-49.40, 122.24, 77.13]) < 0.01 && gap(owl[120].pos, [-48.67, 122.86, 94.93]) < 0.02, "{owl:?}");
        assert!(gap(link[0].pos, [-49.25, 121.32, 76.74]) < 0.01 && gap(link[120].pos, [-49.40, 118.72, 91.82]) < 0.02, "{link:?}");
        let c: Vec<u8> = rf.read_zs("CameraAnimation/Dm_DeathMtTrail_0035.camera.bfres.zs").unwrap();
        assert_eq!(shot_names(&c).unwrap().len(), 2);
        let v: Vec<View> = views(&c, 0, at).unwrap();
        assert!(v.iter().all(|x| gap(x.pos, v[0].pos) < 1e-6) && gap(v[0].look, v[120].look) > 0.1);
    }

    fn marks(b: &[u8], camera: bool) -> Vec<(usize, bool)> {
        if camera {
            return camera_track(b, 0).unwrap().channels.iter().filter_map(|c| c.at).map(|a| (a, true)).collect();
        }
        let mut out: Vec<(usize, bool)> = Vec::new();
        for o in bones(b, 0).unwrap() {
            let root: bool = name(b, ptr_at(b, o).unwrap()).unwrap() == ROOT;
            let n: usize = usize::from(b[o + 0x2e]);
            for i in 0..n {
                out.push((ptr_at(b, o + 8).unwrap() + i * curve::SIZE, root));
            }
        }
        out
    }

    #[test]
    fn a_new_path_reads_back_and_leaves_every_other_byte_alone() {
        let Some(mut rf) = game() else { return };
        let f: Files = load(&mut rf, "Dm_DeathMtTrail_0030");
        let old: Flight = flight(&f.owl, &f.link, &f.camera, f.anchor).unwrap();
        let way: [[f64; 3]; 6] = [old.owl[60].pos, [15.0, 226.0, -80.0], [25.4, 234.9, -22.0], [6.0, 210.0, 32.0], [-40.0, 155.0, 82.0], old.owl[1099].pos];
        let new: Flight = path::fly(&old, &way, 60, 120).unwrap();
        let (mut owl, mut link, mut camera): (Vec<u8>, Vec<u8>, Vec<u8>) = (f.owl.clone(), f.link.clone(), f.camera.clone());
        write_flight(&mut owl, &mut link, &mut camera, f.anchor, &new).unwrap();
        let got: Flight = flight(&owl, &link, &camera, f.anchor).unwrap();
        let mut worst: [f64; 5] = [0.0; 5];
        for i in 0..1100 {
            let pairs: [([f64; 3], [f64; 3]); 5] = [
                (got.owl[i].pos, new.owl[i].pos),
                (got.link[i].pos, new.link[i].pos),
                (got.camera[i].pos, new.camera[i].pos),
                (got.camera[i].look, new.camera[i].look),
                (got.owl[i].rot, new.owl[i].rot),
            ];
            for (w, p) in worst.iter_mut().zip(pairs) {
                *w = w.max(gap(p.0, p.1));
            }
            assert!(gap(got.link[i].rot, new.link[i].rot) < 0.05, "Link turns at {i}");
        }
        println!("round trip, owl, Link, camera, look-at, owl turn: {worst:?}");
        assert!(worst.iter().all(|w| *w < 0.01), "{worst:?}");
        for (was, now, cam) in [(&f.owl, &owl, false), (&f.link, &link, false), (&f.camera, &camera, true)] {
            assert_eq!(was.len(), now.len());
            let mut may: Vec<bool> = vec![false; was.len()];
            for (at, ours) in marks(was, cam) {
                if ours {
                    may[at + 0x12..at + 0x2c].fill(true);
                    for s in curve::spans(was, at).unwrap() {
                        may[s.0..s.1].fill(true);
                    }
                }
            }
            for (at, ours) in marks(was, cam) {
                if !ours {
                    assert!(curve::spans(was, at).unwrap().iter().all(|s| !may[s.0..s.1].contains(&true)), "a shared curve at {at:x}");
                }
            }
            assert!((0..was.len()).all(|i| may[i] || was[i] == now[i]));
        }
    }

    #[test]
    fn a_file_of_another_kind_is_refused() {
        let mut b: Vec<u8> = vec![0; 0x200];
        assert!(clip_names(&b).is_err());
        b[..4].copy_from_slice(b"FRES");
        assert!(clip_names(&b).is_err());
        put16(&mut b, 0xe2, 1).unwrap();
        assert!(clip_names(&b).is_err());
        assert!(shot_names(&b).is_err());
    }
}
