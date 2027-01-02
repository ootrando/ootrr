pub mod sets;

use crate::ainb::build::{NIn, Spec, Src, CONST, IDLE as IDLE_IN, PTR};
use crate::ainb::{audit, graft, root, Ainb, Attachment as Att, Plug};
use crate::byml::{Byml, Node};
use crate::difficulty::backup::IDLE;
use crate::difficulty::hook::{both, flag, switch};
use crate::difficulty::spawn::{ADD_S32, BB_HEAD, BB_PLAIN, BB_S32, BB_SIZES, BB_TYPES, CHECK, CONJUNCTION, GET_S32, LESS_S32, LOCAL, MASK, PARALLEL, SET_S32, U32};
use crate::enhanced_camera::sets::{self as camera_sets, Set, V};
use crate::error::{Error, Res};
use crate::pickup_pack::rows;
use crate::qol::{edit_zs, Have};
use crate::romfs::Romfs as Rf;
use crate::rsizetable::{self as rst, Rst};
use crate::sarc::{self, Entry as E};
use crate::staging::Out;

pub const SETTING: &str = "camera_zoom";
pub const NUM: u16 = 700;

pub const PACK: &str = camera_sets::PACK;
pub const GRAPH: &str = "AI/PlayerCamera.root.ainb";
pub const ACTOR: &str = "PlayerCamera";
pub const ACTOR_INFO: &str = rows::ACTOR_INFO;
pub const MODE_KEY: &str = "OotrrCameraMode";
pub const READY_KEY: &str = "OotrrCameraReady";
pub const HOLD_KEY: &str = "OotrrCameraStickFrames";
pub const HOLD_FRAMES: i32 = 25;
pub const SWITCHER: &str = "ExecutePlayerCameraSwitcher";
pub const CHASE: &str = "ExecutePlayerCameraChase";
pub const LOCK_ON: &str = "ExecutePlayerCameraLockOn";
pub const EQUAL_S32: &str = "QueryMathEqualS32";
pub const INVERT: &str = "QueryInvertBool";
pub const NORMAL: &str = "Normal";
pub const TEMPLATE: &str = "CliffHoldBack";
pub const LOCK_TEMPLATE: &str = "LockOn";
pub const KEEP_PLUG: &str = "Keep";
pub const NAMES: [&str; 4] = ["Name", "Name_Child", "Name_Child_Wide", "Name_Wide"];
pub const ROOT_KIDS: usize = 4;
pub const HEAP_EXTRA: i32 = 0x20000;
pub const SIZE_MARGIN: u64 = 0x4000;

const TRIGS: [&str; 16] = ["TrigA", "TrigB", "TrigDown", "TrigL", "TrigLeft", "TrigLSPush", "TrigMinus", "TrigPlus", "TrigR", "TrigRight", "TrigRSPush", "TrigUp", "TrigX", "TrigY", "TrigZL", "TrigZR"];
const LS: usize = 5;
const RS: usize = 10;
const HOLD_MASK: &str = "ControllerHoldMask";
const TRIG_MASK: &str = "ControllerTrigMask";
pub const STR: usize = 3;
pub const STR_IN: usize = 16;
pub const FLAGS_AT: usize = 8;

pub const EAR_PACK: &str = "Pack/Actor/EventCamera.pack.zs";
pub const EAR: &str = "Target";
pub const EAR_FILE: &str = "Sound/Listener/Target.alto__ListenerParam.bgyml";
pub const EAR_REF: &str = "Work/Sound/Listener/Target.alto__ListenerParam.gyml";
pub const LISTENER: &str = "Component/GameListenerParam/PlayerCamera.game__component__GameListenerParam.bgyml";
pub const LISTENS: &str = "UseListenerParams";
pub const PRESET_ATT: &str = "ListenerChangePresetAttachment";
pub const PRESET: &str = "PresetName";

pub const LOCK_PLUGS: [&str; 8] = ["LockOn", "ForceLockOn", "SituationLockOn", "SituationLockOnManual", "LockOnHuge", "SituationLockOnHuge", "SituationLockOnManualHuge", "Keep"];
pub const LEAD: [&str; 4] = ["Crawl", "Crawl", "", ""];

pub const AIM: &str = "ExecutePlayerCameraAiming";
pub const AIM_PLUGS: [&str; 4] = ["Bow", "BowLockOn", "Boomerang", "Hookshot"];
pub const AIM_MUST: &str = "Bow";
pub const AIM_BASE: &str = "Bow";
pub const AIM_CHILD_BASE: &str = "Bow_Child";

pub const FIRST_NAME: &str = "Near";
pub const FIRST_CHILD: &str = "LatNear";
pub const FOLLOW_NAME: &str = "FovyFar";
pub const FOLLOW_CHILD: &str = "FovyNear";
pub const LOCK_NAME: &str = "RadiusNear";
pub const LOCK_CHILD: &str = "LatOffsetNear";
pub const EYE_AIM_NAME: &str = "FrontPowExponent";
pub const EYE_AIM_CHILD: &str = "BackPowExponent";
pub const OVER_AIM_NAME: &str = "RadiusCurveUp";
pub const OVER_AIM_CHILD: &str = "RadiusCurveDown";

pub const USUAL_AT: i32 = 0;
pub const LEAD_AT: i32 = 1;
pub const FIRST_AT: i32 = 2;
pub const OVER_AT: i32 = 3;
pub const UNREADY: i32 = -1;

pub const OVER_IN: f32 = 60.0;
pub const OVER_OUT: f32 = 47.0;
pub const ARM_HIGH: f32 = 45.0;

pub const CAMERA: &str = "QueryCameraGetCameraParamater";
pub const SUB: &str = "QueryMathSubVector3f";
pub const NORMALIZE: &str = "QueryMathNormalizeVector";
pub const PARTS_OF: &str = "QueryMathVector3fGetElements";
pub const LESS: &str = "QueryMathLessF32";
pub const LESS_EQUAL: &str = "QueryMathLessOrEqualF32";
pub const EVENT: &str = "QueryIsPlayingMainEvent";

const F32: usize = 2;
const VEC: usize = 4;
const CAMERA_AT: i16 = 0;
const CAMERA_POS: i16 = 1;
const Y: i16 = 1;

pub const GEOMETRY: &str = "GeometryParams";
pub const HEIGHT: &str = "Height";
pub const CENTER: &str = "LocalCenter";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fade {
    pub pack: &'static str,
    pub file: &'static str,
    pub height: f32,
    pub center: f32,
}

pub const FADES: [Fade; 2] = [
    Fade { pack: "Pack/Actor/Player_Adult.pack.zs", file: "Component/ActiveCameraAlphaParam/Player.game__component__ActiveCameraAlphaParam.bgyml", height: 0.9, center: 0.45 },
    Fade { pack: "Pack/Actor/Player_Child.pack.zs", file: "Component/ActiveCameraAlphaParam/Player_Child.game__component__ActiveCameraAlphaParam.bgyml", height: 0.6, center: 0.3 },
];

pub const OVER_LAT: f32 = 55.0;
pub const OVER_LOW: f32 = 15.0;
pub const OVER_HIGH: f32 = 89.0;
pub const OVER_RADIUS: f32 = 22.0;
pub const OVER_NEAR: f32 = 12.0;
pub const OVER_FAR: f32 = 30.0;
pub const OVER_FOV_HIGH: f32 = 42.0;
pub const OVER_FOV_LOW: f32 = 36.0;
pub const LOCK_NEAR: f32 = 14.0;
pub const LOCK_FAR: f32 = 30.0;
pub const LOCK_OFFSET: f32 = 45.0;
pub const LOCK_LAT_MIN_AUTO: f32 = 48.0;
pub const LOCK_LAT_MAX: f32 = 89.0;
pub const EYE_PITCH: f32 = 60.0;
pub const EYE_FOV: f32 = 60.0;
pub const EYE_AIM_RADIUS: f32 = 0.20;
pub const SWITCH_RATE: f32 = 0.5;
pub const AIM_NEAR: f32 = 6.0;
pub const AIM_FAR: f32 = 10.0;
pub const AIM_FOV: f32 = 50.0;
pub const AIM_SIDE: f32 = 0.5;

const OVER: [(&str, V); 18] = [
    ("Lat", V::F(OVER_LAT)),
    ("LatMin", V::F(OVER_LOW)),
    ("LatMax", V::F(OVER_HIGH)),
    ("LatLimitMin", V::F(OVER_LOW)),
    ("LatLimitMax", V::F(OVER_HIGH)),
    ("ShieldControlLatMin", V::F(OVER_LOW)),
    ("ShieldControlLatMax", V::F(OVER_HIGH)),
    ("Radius", V::F(OVER_RADIUS)),
    ("RadiusMin", V::F(OVER_NEAR)),
    ("RadiusMax", V::F(OVER_FAR)),
    ("ShieldControlRadiusMin", V::F(OVER_NEAR)),
    ("ShieldControlRadiusMax", V::F(OVER_FAR)),
    ("LatStickScale", V::F(1.0)),
    ("Fovy", V::F(OVER_FOV_HIGH)),
    ("FovyLookUp", V::F(OVER_FOV_LOW)),
    ("LatStartLookUp", V::F(OVER_HIGH)),
    ("LatEndLookUp", V::F(OVER_LOW)),
    ("OffsetYExtraOnLookUp", V::F(0.0)),
];

const FOLLOW_YAW: [(&str, V); 4] = [
    ("IsCameraResetTrigOnly", V::B(true)),
    ("NoChangeManualModeOnCameraReset", V::B(true)),
    ("LngLimitAngleDegree", V::F(-1.0)),
    ("LngStickScale", V::F(1.0)),
];

const OVER_LOCK: [(&str, V); 13] = [
    ("RadiusNear", V::F(LOCK_NEAR)),
    ("RadiusFar", V::F(LOCK_FAR)),
    ("LatOffsetNear", V::F(LOCK_OFFSET)),
    ("LatOffsetNear_High", V::F(LOCK_OFFSET)),
    ("LatOffsetFar", V::F(LOCK_OFFSET)),
    ("LatOffsetFar_High", V::F(LOCK_OFFSET)),
    ("LatMinAuto", V::F(LOCK_LAT_MIN_AUTO)),
    ("LatMaxAuto", V::F(LOCK_LAT_MAX)),
    ("LatMin", V::F(OVER_LOW)),
    ("LatMax", V::F(LOCK_LAT_MAX)),
    ("FovyNormal", V::F(OVER_FOV_HIGH)),
    ("FovyNear", V::F(OVER_FOV_HIGH)),
    ("FovyHigh", V::F(OVER_FOV_HIGH)),
];

const FAST: [(&str, V); 3] = [("Connect", V::Scale(SWITCH_RATE)), ("ConnectFromVariation", V::Scale(SWITCH_RATE)), ("ConnectIndoor", V::Scale(SWITCH_RATE))];

const EYE: [(&str, V); 12] = [
    ("LatMin", V::F(-EYE_PITCH)),
    ("LatMax", V::F(EYE_PITCH)),
    ("LatLimitMin", V::F(-EYE_PITCH)),
    ("LatLimitMax", V::F(EYE_PITCH)),
    ("LngLimitAngleDegree", V::F(-1.0)),
    ("LatStickScale", V::F(1.0)),
    ("LngStickScale", V::F(1.0)),
    ("IsFirstReset", V::B(false)),
    ("Fovy", V::F(EYE_FOV)),
    ("FovyLookUp", V::F(EYE_FOV)),
    ("ShieldControlRadiusMin", V::F(0.0)),
    ("ShieldControlRadiusMax", V::F(0.0)),
];

const OVER_AIM: [(&str, V); 4] = [("RadiusMin", V::F(AIM_NEAR)), ("RadiusMax", V::F(AIM_FAR)), ("Fovy", V::F(AIM_FOV)), ("SideOffset", V::F(AIM_SIDE))];

const EYE_AIM: [(&str, V); 12] = [
    ("RadiusMin", V::F(EYE_AIM_RADIUS)),
    ("RadiusMax", V::F(EYE_AIM_RADIUS)),
    ("SideOffset", V::F(0.0)),
    ("SideOffsetExMinLat", V::F(0.0)),
    ("OffsetZMin", V::F(0.0)),
    ("OffsetZMax", V::F(0.0)),
    ("Fovy", V::F(EYE_FOV)),
    ("FovyOffsetExMinLat", V::F(0.0)),
    ("AtCus", V::F(1.0)),
    ("LatRatioPowExponent", V::F(1.0)),
    ("SetupLatForAuto", V::F(0.0)),
    ("SetupLatOffsetForAuto", V::F(0.0)),
];

const fn join<const N: usize>(parts: &[&[(&'static str, V)]]) -> [(&'static str, V); N] {
    let mut out: [(&str, V); N] = [("", V::F(0.0)); N];
    let mut n: usize = 0;
    let mut p: usize = 0;
    while p < parts.len() {
        let mut i: usize = 0;
        while i < parts[p].len() {
            out[n] = parts[p][i];
            n += 1;
            i += 1;
        }
        p += 1;
    }
    assert!(n == N);
    out
}

const OVER_FOLLOW: [(&str, V); 25] = join(&[&OVER, &FOLLOW_YAW, &FAST]);
const EYE_FAST: [(&str, V); 15] = join(&[&EYE, &FAST]);

pub const SETS: [Set; 10] = [
    Set { name: FIRST_NAME, base: "Crawl", keys: &EYE_FAST },
    Set { name: FIRST_CHILD, base: "Crawl", keys: &EYE_FAST },
    Set { name: FOLLOW_NAME, base: "Normal", keys: &OVER_FOLLOW },
    Set { name: FOLLOW_CHILD, base: "Normal_Child", keys: &OVER_FOLLOW },
    Set { name: LOCK_NAME, base: "LockOn", keys: &OVER_LOCK },
    Set { name: LOCK_CHILD, base: "LockOn_Child", keys: &OVER_LOCK },
    Set { name: EYE_AIM_NAME, base: AIM_BASE, keys: &EYE_AIM },
    Set { name: EYE_AIM_CHILD, base: AIM_CHILD_BASE, keys: &EYE_AIM },
    Set { name: OVER_AIM_NAME, base: AIM_BASE, keys: &OVER_AIM },
    Set { name: OVER_AIM_CHILD, base: AIM_CHILD_BASE, keys: &OVER_AIM },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mode {
    pub sets: [&'static str; 4],
    pub lock: Option<[&'static str; 4]>,
    pub aim: [&'static str; 4],
    pub at: i32,
    pub high: bool,
}

pub const FIRST: Mode = Mode { sets: [FIRST_NAME, FIRST_CHILD, "", ""], lock: None, aim: [EYE_AIM_NAME, EYE_AIM_CHILD, "", ""], at: FIRST_AT, high: false };
pub const FOLLOW: Mode = Mode { sets: [FOLLOW_NAME, FOLLOW_CHILD, "", ""], lock: Some([LOCK_NAME, LOCK_CHILD, "", ""]), aim: [OVER_AIM_NAME, OVER_AIM_CHILD, "", ""], at: OVER_AT, high: true };
pub const MODES: [Mode; 2] = [FIRST, FOLLOW];

pub const TIP: &str = "Hold the right stick for first-person, or tilt high above Link for an overhead view. Tap the right stick to recenter and return to the usual view. Experimental.";
pub const NOTE: &str = "Enhanced Camera: hold the right stick to enter first-person, or tilt the right stick high above Link for an overhead view (tilt down to return). Tapping the right stick keeps vanilla recenter in the usual view and returns from first-person or overhead. Z-targeting keeps the view you chose, and aiming stays first-person in First-person and pulls back behind Link in Overhead. Climbing, swimming, horse riding, cutscenes and indoor rooms keep their usual view. Experimental.";

fn sine(degrees: f32) -> f32 {
    degrees.to_radians().sin()
}

fn seed_name(n: &str) -> String {
    format!("ootrr camera modes {n}")
}

fn route(a: &mut Ainb, from: usize, to: usize, out: &str, input: &str) -> Res<()> {
    let want: u32 = a.pool.add(input);
    let label: u32 = a.pool.add(out);
    let at: usize = a
        .params
        .get(to)
        .ok_or(Error::Format("camera views: no such reader"))?
        .group(0)
        .iter()
        .position(|p| p.a as usize == from && p.b == want)
        .ok_or(Error::Format("camera views: the reader does not have that link"))?;
    a.params[to].remove_plug(0, at)?;
    let n: usize = a.params.get(from).ok_or(Error::Format("camera views: no such source"))?.pl[0][0] as usize;
    a.params[from].add_plug(0, n, Plug { a: to as u32, b: label, extra: Vec::new() })
}

fn checker<'a>(seed: &'a str, mask: usize, at: i16, read: &[usize]) -> Spec<'a> {
    let mut s: Spec = Spec::query(CHECK, seed);
    s.ins.push(NIn { k: PTR, name: TRIG_MASK, class: U32, src: Src::Link(mask, at) });
    for (i, n) in TRIGS.iter().enumerate() {
        s = if read.contains(&i) { s.out(1, n) } else { s.spare(1, n) };
    }
    s
}

struct Keys {
    rows: Vec<Vec<[u8; 8]>>,
    values: Vec<Vec<u8>>,
}

fn read_keys(bb: &[u8]) -> Res<Keys> {
    let bad: Error = Error::Format("camera views: the blackboard is not the layout this edit reads");
    let head: &[u8] = bb.get(..BB_HEAD).ok_or(Error::Format("camera views: the blackboard is too short"))?;
    let mut rows: Vec<Vec<[u8; 8]>> = Vec::new();
    let mut values: Vec<Vec<u8>> = Vec::new();
    let mut seen: usize = 0;
    for t in 0..BB_TYPES {
        let n: usize = u16::from_le_bytes([head[t * 8], head[t * 8 + 1]]) as usize;
        let at: usize = u16::from_le_bytes([head[t * 8 + 2], head[t * 8 + 3]]) as usize;
        if n > 0 && at != seen {
            return Err(bad);
        }
        let mut mine: Vec<[u8; 8]> = Vec::new();
        for i in seen..seen + n {
            let r: &[u8] = bb.get(BB_HEAD + i * 8..BB_HEAD + i * 8 + 8).ok_or(Error::Format("camera views: a blackboard row is missing"))?;
            mine.push([r[0], r[1], r[2], r[3], r[4], r[5], r[6], r[7]]);
        }
        seen += n;
        rows.push(mine);
        values.push(Vec::new());
    }
    let base: usize = BB_HEAD + seen * 8;
    let mut off: usize = 0;
    for t in 0..BB_TYPES {
        let n: usize = rows[t].len() * BB_SIZES[t];
        if n > 0 && u16::from_le_bytes([head[t * 8 + 4], head[t * 8 + 5]]) as usize != off {
            return Err(Error::Format("camera views: the blackboard values are out of order"));
        }
        values[t] = bb.get(base + off..base + off + n).ok_or(Error::Format("camera views: the blackboard values are short"))?.to_vec();
        off += n;
    }
    if base + off != bb.len() {
        return Err(Error::Format("camera views: stray bytes after the blackboard"));
    }
    Ok(Keys { rows, values })
}

fn write_keys(k: &Keys) -> Vec<u8> {
    let mut head: Vec<u8> = Vec::new();
    let mut rows: Vec<u8> = Vec::new();
    let mut values: Vec<u8> = Vec::new();
    let mut index: u16 = 0;
    for t in 0..BB_TYPES {
        let mine: &[[u8; 8]] = &k.rows[t];
        let (at, offset): (u16, u16) = if index == 0 && mine.is_empty() { (0, 0) } else { (index, values.len() as u16) };
        head.extend_from_slice(&(mine.len() as u16).to_le_bytes());
        head.extend_from_slice(&at.to_le_bytes());
        head.extend_from_slice(&offset.to_le_bytes());
        head.extend_from_slice(&[0; 2]);
        for r in mine {
            rows.extend_from_slice(r);
        }
        values.extend_from_slice(&k.values[t]);
        index += mine.len() as u16;
    }
    [head, rows, values].concat()
}

fn add_keys(a: &mut Ainb, keys: &[(usize, &str)]) -> Res<()> {
    let mut k: Keys = read_keys(&a.bb)?;
    let notes: u32 = a.pool.add("");
    for (t, key_name) in keys {
        if *t >= BB_TYPES || BB_SIZES[*t] == 0 {
            return Err(Error::Format("camera views: that kind of local key is not supported"));
        }
        let w: u32 = a.pool.add(key_name);
        if k.rows.iter().flatten().any(|r| u32::from_le_bytes([r[0], r[1], r[2], r[3]]) & 0x3f_ffff == w) {
            return Err(Error::Msg(format!("camera views: the graph already has a local key {key_name}")));
        }
        let mut r: [u8; 8] = [0; 8];
        r[..4].copy_from_slice(&(w | BB_PLAIN).to_le_bytes());
        r[4..].copy_from_slice(&notes.to_le_bytes());
        k.rows[*t].push(r);
        k.values[*t].extend(std::iter::repeat_n(0u8, BB_SIZES[*t]));
    }
    a.bb = write_keys(&k);
    Ok(())
}

fn get_s32(a: &mut Ainb, seed: &str, key: &str) -> Res<usize> {
    let k: Vec<u8> = a.pool.add(key).to_le_bytes().to_vec();
    a.add_node(&Spec::query(GET_S32, seed).prop(0, "BlackboardType", LOCAL.to_le_bytes().to_vec()).prop(3, "BlackboardKey", k).out(0, "S32"))
}

fn put_s32(a: &mut Ainb, n: &str, key: &str, v: i32, once: bool) -> Res<usize> {
    let k: Vec<u8> = a.pool.add(key).to_le_bytes().to_vec();
    a.add_node(&Spec::node(SET_S32, &seed_name(n)).prop(0, "BlackboardType", LOCAL.to_le_bytes().to_vec()).prop(1, "ExecuteOnce", flag(once)).prop(1, "IsIgnoreNotExistsError", flag(false)).prop(3, "BlackboardKey", k).constant(0, "S32", v.to_le_bytes().to_vec()))
}

fn is_s32(a: &mut Ainb, seed: &str, now: usize, v: i32) -> Res<usize> {
    a.add_node(&Spec::query(EQUAL_S32, seed).linked(0, "S32", now, 0).constant(0, "S32Base", v.to_le_bytes().to_vec()).out(1, "Bool"))
}

fn compare(a: &mut Ainb, kind: &str, n: &str, y: usize, limit: f32) -> Res<usize> {
    a.add_node(&Spec::query(kind, &seed_name(n)).linked(F32, "F32", y, Y).constant(F32, "F32Base", limit.to_le_bytes().to_vec()).out(1, "Bool"))
}

fn not(a: &mut Ainb, n: &str, x: usize, at: usize) -> Res<usize> {
    a.add_node(&Spec::query(INVERT, &seed_name(n)).linked(1, "Bool", x, at as i16).out(1, "Bool"))
}

fn all(a: &mut Ainb, n: &str, xs: &[usize]) -> Res<usize> {
    let (first, rest): (&usize, &[usize]) = xs.split_first().ok_or(Error::Format("camera views: nothing to join"))?;
    let mut at: usize = *first;
    for (i, x) in rest.iter().enumerate() {
        at = a.add_node(&Spec::query(CONJUNCTION, &seed_name(&format!("{n} {i}"))).linked(1, "ValueA", at, 0).linked(1, "ValueB", *x, 0).out(1, "Result"))?;
    }
    Ok(at)
}

fn height(a: &mut Ainb, n: &str, from: usize, out: &str) -> Res<usize> {
    let y: usize = a.add_node(&Spec::query(PARTS_OF, &seed_name(n)).linked(VEC, "Vector", from, 0).spare(F32, "f32_X").out(F32, "f32_Y").spare(F32, "f32_Z"))?;
    route(a, from, y, out, "Vector")?;
    Ok(y)
}

fn pitch(a: &mut Ainb) -> Res<usize> {
    let cam: usize = a.add_node(&Spec::query(CAMERA, &seed_name("camera")).spare(F32, "Fovy").out(VEC, "CameraAt").out(VEC, "CameraPos").spare(VEC, "Up"))?;
    let sub: usize = a.add_node(&Spec::query(SUB, &seed_name("back")).linked(VEC, "InputA", cam, CAMERA_POS).linked(VEC, "InputB", cam, CAMERA_AT).out(VEC, "Result"))?;
    route(a, cam, sub, "CameraPos", "InputA")?;
    route(a, cam, sub, "CameraAt", "InputB")?;
    let unit: usize = a.add_node(&Spec::query(NORMALIZE, &seed_name("unit")).linked(VEC, "Vector3f", sub, 0).spare(F32, "Magnitude").out(VEC, "Vector3f"))?;
    route(a, sub, unit, "Result", "Vector3f")?;
    height(a, "pitch", unit, "Vector3f")
}

fn count_up(a: &mut Ainb, frames: usize) -> Res<usize> {
    let next: usize = a.add_node(&Spec::query(ADD_S32, &seed_name("next frame")).linked(0, "InputA", frames, 0).constant(0, "InputB", 1i32.to_le_bytes().to_vec()).out(0, "Result"))?;
    let k: Vec<u8> = a.pool.add(HOLD_KEY).to_le_bytes().to_vec();
    a.add_node(&Spec::node(SET_S32, &seed_name("count up")).prop(0, "BlackboardType", LOCAL.to_le_bytes().to_vec()).prop(1, "ExecuteOnce", flag(false)).prop(1, "IsIgnoreNotExistsError", flag(false)).prop(3, "BlackboardKey", k).linked(0, "S32", next, 0))
}

fn below(a: &mut Ainb, n: &str, frames: usize, limit: i32) -> Res<usize> {
    a.add_node(&Spec::query(LESS_S32, &seed_name(n)).linked(0, "S32", frames, 0).constant(0, "S32Base", limit.to_le_bytes().to_vec()).out(1, "Bool"))
}

fn stick_rules(a: &mut Ainb, now: usize, usual: usize, rest: usize) -> Res<usize> {
    let user: u32 = a.pool.add("");
    let mask_seed: String = seed_name("mask");
    let spec: Spec = Spec::query(MASK, &mask_seed)
        .constant(0, "ControllerIndex", vec![0; 4])
        .idle(3, "ControllerUserName", user.to_le_bytes().to_vec())
        .out_ptr(HOLD_MASK, U32)
        .spare_ptr("ControllerReleaseMask", U32)
        .spare_ptr("ControllerRepeatMask", U32)
        .spare_ptr(TRIG_MASK, U32)
        .spare_ptr("ControllerTrigWithRepeatMask", U32);
    let mask: usize = a.add_node(&spec)?;
    let held: usize = a.add_node(&checker(&seed_name("hold check"), mask, 0, &[LS, RS]))?;
    route(a, mask, held, HOLD_MASK, TRIG_MASK)?;
    let frames: usize = get_s32(a, &seed_name("stick frames"), HOLD_KEY)?;
    let free: usize = not(a, "left stick free", held, LS)?;
    let alone: usize = a.add_node(&Spec::query(CONJUNCTION, &seed_name("right stick alone")).linked(1, "ValueA", held, RS as i16).linked(1, "ValueB", free, 0).out(1, "Result"))?;
    let full: usize = is_s32(a, &seed_name("held long enough"), frames, HOLD_FRAMES)?;
    let short: usize = below(a, "short press", frames, HOLD_FRAMES)?;
    let none: usize = below(a, "no press", frames, 1)?;
    let positive: usize = not(a, "some press", none, 0)?;
    let away: usize = not(a, "away from usual", usual, 0)?;
    let tapped: usize = all(a, "tapped out", &[free, positive, short, away])?;
    let first: usize = is_s32(a, &seed_name("already first"), now, FIRST_AT)?;

    let keep: usize = a.add_node(&Spec::node(IDLE, &seed_name("keep first")))?;
    let enter: usize = put_s32(a, "hold enter set", MODE_KEY, LEAD_AT, false)?;
    let view: usize = a.add_node(&switch(&seed_name("hold enter gate"), first, keep, enter))?;
    let spent: usize = put_s32(a, "hold spent", HOLD_KEY, HOLD_FRAMES + 1, false)?;
    let entered: usize = a.add_node(&both(&seed_name("hold entered"), view, spent))?;
    let more: usize = count_up(a, frames)?;
    let wait: usize = a.add_node(&Spec::node(IDLE, &seed_name("hold idle")))?;
    let counting: usize = a.add_node(&switch(&seed_name("count gate"), short, more, wait))?;
    let holding: usize = a.add_node(&switch(&seed_name("hold gate"), full, entered, counting))?;

    let leave: usize = put_s32(a, "tap out set", MODE_KEY, USUAL_AT, false)?;
    let tap_clear: usize = put_s32(a, "tap out clear", HOLD_KEY, 0, false)?;
    let left: usize = a.add_node(&both(&seed_name("tap left"), leave, tap_clear))?;
    let clear: usize = put_s32(a, "release clear", HOLD_KEY, 0, false)?;
    let released: usize = a.add_node(&both(&seed_name("released"), clear, rest))?;
    let settle: usize = a.add_node(&switch(&seed_name("release gate"), positive, released, rest))?;
    let up: usize = a.add_node(&switch(&seed_name("tap gate"), tapped, left, settle))?;
    a.add_node(&switch(&seed_name("stick gate"), alone, holding, up))
}

fn tilt_rules(a: &mut Ainb, now: usize, usual: usize) -> Res<usize> {
    let ready: usize = get_s32(a, &seed_name("ready"), READY_KEY)?;
    let y: usize = pitch(a)?;
    let over: usize = is_s32(a, &seed_name("over"), now, OVER_AT)?;
    let usual_ready: usize = is_s32(a, &seed_name("usual ready"), ready, USUAL_AT)?;
    let over_ready: usize = is_s32(a, &seed_name("over ready"), ready, OVER_AT)?;
    let not_high: usize = compare(a, LESS, "not high", y, sine(OVER_IN))?;
    let high: usize = not(a, "high", not_high, 0)?;
    let leave_over: usize = compare(a, LESS_EQUAL, "leave over", y, sine(OVER_OUT))?;
    let stay_over: usize = not(a, "stay over", leave_over, 0)?;
    let arm_not_high: usize = compare(a, LESS, "arm not high", y, sine(ARM_HIGH))?;
    let unset_usual: usize = not(a, "usual unset", usual_ready, 0)?;
    let unset_over: usize = not(a, "over unset", over_ready, 0)?;
    let rules: [(&str, &[usize], &str, i32); 4] = [
        ("enter over", &[usual, usual_ready, high], MODE_KEY, OVER_AT),
        ("tilt out of over", &[over, over_ready, leave_over], MODE_KEY, USUAL_AT),
        ("ready usual", &[usual, unset_usual, arm_not_high], READY_KEY, USUAL_AT),
        ("ready over", &[over, unset_over, stay_over], READY_KEY, OVER_AT),
    ];
    let mut rest: usize = a.add_node(&Spec::node(IDLE, &seed_name("idle")))?;
    for (n, xs, key, v) in rules.iter().rev() {
        let on: usize = all(a, n, xs)?;
        let set: usize = put_s32(a, &format!("{n} set"), key, *v, false)?;
        rest = a.add_node(&switch(&seed_name(&format!("{n} gate")), on, set, rest))?;
    }
    let playing: usize = a.add_node(&Spec::query(EVENT, &seed_name("event")).out(1, "IsPlayingMainEvent").spare(3, "PlayingMainEventName"))?;
    let wait: usize = a.add_node(&Spec::node(IDLE, &seed_name("event idle")))?;
    a.add_node(&switch(&seed_name("event gate"), playing, wait, rest))
}

fn walking(a: &mut Ainb, now: usize, chain: usize) -> Res<usize> {
    let usual: usize = is_s32(a, &seed_name("usual"), now, USUAL_AT)?;
    let rules: usize = tilt_rules(a, now, usual)?;
    let gate: usize = stick_rules(a, now, usual, rules)?;
    let shown: usize = a.add_node(&both(&seed_name("shown"), chain, gate))?;
    let start: usize = put_s32(a, "start", READY_KEY, UNREADY, true)?;
    a.add_node(&both(&seed_name("walking"), start, shown))
}

fn set_name(a: &mut Ainb, el: usize, field: &str, v: &str) -> Res<()> {
    let g: usize = a.find_in(el, STR, field).ok_or_else(|| Error::Msg(format!("camera views: the camera copy has no {field}")))?;
    let w: u32 = a.pool.add(v);
    a.set_in_val(STR, g, &w.to_le_bytes())?;
    let fl: u32 = if v.is_empty() { IDLE_IN } else { CONST };
    let o: usize = g * STR_IN + FLAGS_AT;
    a.ins[STR].get_mut(o..o + 4).ok_or(Error::Format("camera views: input out of range"))?.copy_from_slice(&fl.to_le_bytes());
    Ok(())
}

fn hear_at(a: &mut Ainb, el: usize, preset: &str) -> Res<()> {
    let js: Vec<usize> = a.el_atts(el);
    let [j] = js.as_slice() else {
        return Err(Error::Format("camera views: a chase copy does not have one listener attachment"));
    };
    if a.att_name(*j) != PRESET_ATT {
        return Err(Error::Format("camera views: a chase copy's attachment is not the listener preset"));
    }
    a.set_att_str(*j, PRESET, preset)
}

fn node_named(a: &Ainb, class: &str, set: &str) -> Res<usize> {
    let hits: Vec<usize> = a.find_els(class).into_iter().filter(|i| a.in_str(*i, NAMES[0]) == Some(set)).collect();
    match hits.as_slice() {
        [one] => Ok(*one),
        _ => Err(Error::Msg(format!("camera views: expected one {set} {class} node, found {}", hits.len()))),
    }
}

fn lock_template(a: &Ainb) -> Res<usize> {
    let (sw, _): (usize, usize) = normal_plug(a)?;
    let el: usize = a.params[sw].group(2).iter().find(|p| a.s(p.b) == LOCK_TEMPLATE).map(|p| p.a as usize).ok_or(Error::Format("camera views: the switcher has no LockOn plug"))?;
    if a.el_name(el) != LOCK_ON || a.in_str(el, NAMES[0]) != Some(LOCK_TEMPLATE) {
        return Err(Error::Format("camera views: the LockOn plug is not the vanilla LockOn node"));
    }
    Ok(el)
}

fn aimable(a: &Ainb, el: usize) -> bool {
    if el >= a.els.len() || a.el_type(el) != 0 || a.el_name(el) != AIM || a.in_str(el, NAMES[0]).is_none() || a.in_str(el, NAMES[1]).is_none() {
        return false;
    }
    let mut trial: Ainb = a.clone();
    graft(&mut trial, a, &[el], "ootrr camera modes aim probe").is_ok()
}

pub fn aim_targets(a: &Ainb) -> Res<Vec<(&'static str, usize)>> {
    let (sw, _): (usize, usize) = normal_plug(a)?;
    let mut out: Vec<(&'static str, usize)> = Vec::new();
    for aim_name in AIM_PLUGS {
        let el: Option<usize> = a.params[sw].group(2).iter().find(|p| a.s(p.b) == aim_name).map(|p| p.a as usize);
        if let Some(el) = el
            && aimable(a, el)
        {
            out.push((aim_name, el));
        }
    }
    Ok(out)
}

pub fn normal_plug(a: &Ainb) -> Res<(usize, usize)> {
    let sws: Vec<usize> = a.find_els(SWITCHER);
    let [sw] = sws.as_slice() else {
        return Err(Error::Format("camera views: expected one camera switcher"));
    };
    let at: usize = a.params[*sw].group(2).iter().position(|p| a.s(p.b) == NORMAL).ok_or(Error::Format("camera views: the switcher has no Normal plug"))?;
    Ok((*sw, a.params[*sw].pl[2][1] as usize + at))
}

fn same_att(x: &Att, y: &Att) -> bool {
    x.hdr[..4] == y.hdr[..4] && x.hdr[8..] == y.hdr[8..] && x.blk[..56] == y.blk[..56] && [60, 68, 76, 84, 92].iter().all(|o| x.blk[*o..*o + 4] == y.blk[*o..*o + 4])
}

fn finish(a: &Ainb) -> Res<Vec<u8>> {
    let bad: Vec<String> = audit(a);
    if !bad.is_empty() {
        return Err(Error::Msg(format!("camera views: {}", bad.join(", "))));
    }
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    let same_atts: bool = back.atts.len() == a.atts.len() && back.atts.iter().zip(&a.atts).all(|(x, y)| same_att(x, y));
    if back.write()? != out || back.bb != a.bb || back.params != a.params || back.props != a.props || back.ins != a.ins || back.outs != a.outs || back.qids != a.qids || !same_atts || back.att_idx != a.att_idx {
        return Err(Error::Format("camera views: the written graph does not read back"));
    }
    Ok(out)
}

pub fn patch_graph(raw: &[u8]) -> Res<Vec<u8>> {
    let src: Ainb = Ainb::parse(raw)?;
    let mut a: Ainb = src.clone();
    if !a.find_els(EQUAL_S32).is_empty() {
        return Err(Error::Format("camera views: the camera graph is already patched"));
    }
    let top: usize = root(&a).ok_or(Error::Format("camera views: the camera graph has no root"))?;
    if a.el_type(top) != PARALLEL || a.params[top].group(2).len() != ROOT_KIDS {
        return Err(Error::Format("camera views: the camera root is not the four way parallel this edit was written for"));
    }
    let (sw, plug): (usize, usize) = normal_plug(&a)?;
    let normal: usize = a.params[sw].plugs[plug].a as usize;
    if a.el_name(normal) != CHASE || a.in_str(normal, NAMES[0]) != Some(NORMAL) {
        return Err(Error::Format("camera views: the Normal plug is not the game's own follow camera"));
    }
    let template: usize = node_named(&src, CHASE, TEMPLATE)?;
    let lock_tpl: usize = lock_template(&src)?;
    add_keys(&mut a, &[(BB_S32, MODE_KEY), (BB_S32, READY_KEY), (BB_S32, HOLD_KEY)])?;
    let now: usize = get_s32(&mut a, &seed_name("mode"), MODE_KEY)?;
    let mut below: usize = normal;
    for (i, m) in MODES.iter().enumerate().rev() {
        let copy: usize = graft(&mut a, &src, &[template], &seed_name(&format!("chase {}", i + 1)))?[0];
        for (n, v) in NAMES.iter().zip(m.sets) {
            set_name(&mut a, copy, n, v)?;
        }
        if m.high {
            hear_at(&mut a, copy, EAR)?;
        }
        let on: usize = is_s32(&mut a, &seed_name(&format!("is {}", i + 1)), now, m.at)?;
        below = a.add_node(&switch(&seed_name(&format!("pick {}", i + 1)), on, copy, below))?;
    }
    let walk: usize = walking(&mut a, now, below)?;
    let lead: usize = graft(&mut a, &src, &[template], &seed_name("lead chase"))?[0];
    for (n, v) in NAMES.iter().zip(LEAD) {
        set_name(&mut a, lead, n, v)?;
    }
    let inside: usize = is_s32(&mut a, &seed_name("lead"), now, LEAD_AT)?;
    let lead_pick: usize = a.add_node(&switch(&seed_name("lead pick"), inside, lead, walk))?;
    a.params[sw].plugs[plug].a = lead_pick as u32;
    for lock_name in LOCK_PLUGS {
        let at: usize = a.params[sw].group(2).iter().position(|p| a.s(p.b) == lock_name).ok_or_else(|| Error::Msg(format!("camera views: the switcher has no {lock_name} plug")))?;
        let lp: usize = a.params[sw].pl[2][1] as usize + at;
        let mut low: usize = a.params[sw].plugs[lp].a as usize;
        for (i, m) in MODES.iter().enumerate().rev() {
            let tag = |n: &str| format!("ootrr camera modes {lock_name} {} {n}", i + 1);
            let (tpl, target_sets): (usize, [&str; 4]) = match m.lock {
                Some(ls) if lock_name != KEEP_PLUG => (lock_tpl, ls),
                _ => (template, m.sets),
            };
            let copy: usize = graft(&mut a, &src, &[tpl], &tag("chase"))?[0];
            for (n, v) in NAMES.iter().zip(target_sets) {
                set_name(&mut a, copy, n, v)?;
            }
            if m.high {
                hear_at(&mut a, copy, EAR)?;
            }
            let on: usize = is_s32(&mut a, &tag("is"), now, m.at)?;
            low = a.add_node(&switch(&tag("pick"), on, copy, low))?;
        }
        a.params[sw].plugs[lp].a = low as u32;
    }
    let aims: Vec<(&str, usize)> = aim_targets(&src)?;
    if !aims.iter().any(|x| x.0 == AIM_MUST) {
        return Err(Error::Msg(format!("camera views: the {AIM_MUST} plug is not the plain aiming camera this edit wraps")));
    }
    for (aim_name, vanilla) in aims {
        let at: usize = a.params[sw].group(2).iter().position(|p| a.s(p.b) == aim_name).ok_or_else(|| Error::Msg(format!("camera views: the switcher has no {aim_name} plug")))?;
        let lp: usize = a.params[sw].pl[2][1] as usize + at;
        let mut low: usize = vanilla;
        for (i, m) in MODES.iter().enumerate().rev() {
            let tag = |n: &str| format!("ootrr camera modes {aim_name} {} {n}", i + 1);
            let copy: usize = graft(&mut a, &src, &[vanilla], &tag("aim"))?[0];
            for (n, v) in NAMES.iter().zip(m.aim) {
                if a.find_in(copy, STR, n).is_some() {
                    set_name(&mut a, copy, n, v)?;
                }
            }
            let on: usize = is_s32(&mut a, &tag("is"), now, m.at)?;
            low = a.add_node(&switch(&tag("pick"), on, copy, low))?;
        }
        a.params[sw].plugs[lp].a = low as u32;
    }
    let lead_set: usize = put_s32(&mut a, "lead set", MODE_KEY, FIRST_AT, false)?;
    let lead_idle: usize = a.add_node(&Spec::node(IDLE, &seed_name("lead idle")))?;
    let lead_gate: usize = a.add_node(&switch(&seed_name("lead gate"), inside, lead_set, lead_idle))?;
    let blank: u32 = a.pool.add("");
    a.params[top].add_plug(2, ROOT_KIDS, Plug { a: lead_gate as u32, b: blank, extra: Vec::new() })?;
    finish(&a)
}

fn add_ear(pack: &mut Vec<E>, ear: &[u8]) -> Res<()> {
    if sarc::get(pack, EAR_FILE).is_some() {
        return Err(Error::Format("camera views: the camera pack already has the listener preset"));
    }
    let raw: Vec<u8> = sarc::get(pack, LISTENER).ok_or(Error::Format("camera views: the camera pack has no listener settings"))?.data.clone();
    let mut y: Byml = Byml::parse(&raw)?;
    let list: &mut Vec<Node> = y.root.get_mut(LISTENS).and_then(|n| n.as_arr_mut()).ok_or(Error::Format("camera views: the listener settings have no preset list"))?;
    if list.iter().any(|n| n.as_str() == Some(EAR_REF)) {
        return Err(Error::Format("camera views: the listener settings already list the preset"));
    }
    list.push(Node::Str(EAR_REF.to_string()));
    sarc::set(pack, LISTENER, y.write()?);
    sarc::set(pack, EAR_FILE, ear.to_vec());
    Ok(())
}

pub fn ear_of(rf: &mut Rf) -> Res<Vec<u8>> {
    let es: Vec<E> = sarc::parse(&rf.read_zs(EAR_PACK)?)?;
    Ok(sarc::get(&es, EAR_FILE).ok_or(Error::Format("camera views: the event camera pack has no Target listener preset"))?.data.clone())
}

pub fn patch_pack(raw: &[u8], ear: &[u8]) -> Res<Vec<u8>> {
    let mut es: Vec<E> = sarc::parse(raw)?;
    let data: Vec<u8> = sarc::get(&es, GRAPH).ok_or(Error::Format("camera views: the camera pack has no camera graph"))?.data.clone();
    sarc::set(&mut es, GRAPH, patch_graph(&data)?);
    add_ear(&mut es, ear)?;
    let old: Vec<u8> = sarc::get(&es, camera_sets::FILE).ok_or(Error::Format("camera views: the camera pack has no camera table"))?.data.clone();
    let t: Vec<u8> = camera_sets::add(&old, &SETS)?;
    sarc::set(&mut es, camera_sets::FILE, t.clone());
    let have: Vec<String> = camera_sets::names(&t)?;
    for n in MODES.iter().flat_map(|m| m.sets.into_iter().chain(m.lock.into_iter().flatten())).filter(|n| !n.is_empty()) {
        if !have.iter().any(|h| h == n) {
            return Err(Error::Msg(format!("camera views: a mode names the camera set {n}, which the camera table does not have")));
        }
    }
    sarc::write(&es)
}

fn fade_shape(y: &mut Byml) -> Option<&mut Node> {
    y.root.get_mut(GEOMETRY)?.as_arr_mut()?.first_mut()
}

fn fade_mid(shape: &mut Node) -> Option<&mut Node> {
    match shape.get_mut(CENTER)? {
        Node::Arr(v) => v.get_mut(1),
        Node::Map(m) => m.iter_mut().find(|e| e.0 == "Y").map(|e| &mut e.1),
        _ => None,
    }
}

pub fn fade_of(raw: &[u8]) -> Res<(f32, f32)> {
    let mut y: Byml = Byml::parse(raw)?;
    let shape: &mut Node = fade_shape(&mut y).ok_or(Error::Format("camera views: the player fade has no shape"))?;
    let h: f32 = match shape.get(HEIGHT) {
        Some(Node::F32(v)) => *v,
        _ => return Err(Error::Format("camera views: the player fade shape has no height")),
    };
    let c: f32 = match fade_mid(shape) {
        Some(Node::F32(v)) => *v,
        _ => return Err(Error::Format("camera views: the player fade shape has no centre height")),
    };
    Ok((h, c))
}

pub fn patch_fade(raw: &[u8], height: f32, center: f32) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let shape: &mut Node = fade_shape(&mut y).ok_or(Error::Format("camera views: the player fade has no shape"))?;
    match shape.get_mut(HEIGHT) {
        Some(n) if matches!(n, Node::F32(_)) => *n = Node::F32(height),
        _ => return Err(Error::Format("camera views: the player fade shape has no height")),
    }
    match fade_mid(shape) {
        Some(n) if matches!(n, Node::F32(_)) => *n = Node::F32(center),
        _ => return Err(Error::Format("camera views: the player fade shape has no centre height")),
    }
    let out: Vec<u8> = y.write()?;
    if fade_of(&out)? != (height, center) {
        return Err(Error::Format("camera views: the player fade does not read back"));
    }
    Ok(out)
}

pub fn patch_fade_pack(raw: &[u8], f: &Fade) -> Res<Vec<u8>> {
    let mut es: Vec<E> = sarc::parse(raw)?;
    let data: Vec<u8> = sarc::get(&es, f.file).ok_or_else(|| Error::Msg(format!("camera views: {} has no {}", f.pack, f.file)))?.data.clone();
    sarc::set(&mut es, f.file, patch_fade(&data, f.height, f.center)?);
    sarc::write(&es)
}

pub fn heap_of(y: &Byml) -> Option<i32> {
    match rows::find(y, ACTOR)?.get(rows::HEAP)? {
        Node::I32(v) => Some(*v),
        Node::U32(v) => i32::try_from(*v).ok(),
        _ => None,
    }
}

pub fn grow_heap(raw: &[u8], extra: i32) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let old: i32 = heap_of(&y).ok_or(Error::Format("camera views: the actor table has no camera heap size"))?;
    let new: i32 = old.checked_add(extra).ok_or(Error::Format("camera views: the heap size does not fit"))?;
    let all: &mut Vec<Node> = y.root.as_arr_mut().ok_or(Error::Format("camera views: the actor table is not a row list"))?;
    let row: &mut Node = all.iter_mut().find(|r| rows::id(r) == Some(ACTOR)).ok_or(Error::Format("camera views: no camera row"))?;
    let v: Node = match row.get(rows::HEAP) {
        Some(Node::U32(_)) => Node::U32(new as u32),
        _ => Node::I32(new),
    };
    row.set(rows::HEAP, v);
    let out: Vec<u8> = y.write()?;
    if heap_of(&Byml::parse(&out)?) != Some(new) {
        return Err(Error::Format("camera views: the actor table does not read back"));
    }
    Ok(out)
}

pub fn play(rf: &mut Rf, have: Have) -> Res<Vec<Out>> {
    let ear: Vec<u8> = ear_of(rf)?;
    let mut outs: Vec<Out> = vec![edit_zs(rf, have, PACK, |raw| patch_pack(raw, &ear))?, edit_zs(rf, have, ACTOR_INFO, |raw| grow_heap(raw, HEAP_EXTRA))?];
    for f in &FADES {
        outs.push(edit_zs(rf, have, f.pack, |raw| patch_fade_pack(raw, f))?);
    }
    Ok(outs)
}

pub fn worked(rf: &mut Rf, pk: &crate::modpack::Pack, late: &mut Vec<Out>) -> Res<()> {
    let work: std::path::PathBuf = pk.work.join("romfs");
    let outs: Vec<Out> = {
        let have = |p: &str| -> Option<Vec<u8>> { late.iter().rev().find(|x| x.path == p).map(|x| x.z.clone()).or_else(|| std::fs::read(p.split('/').fold(work.clone(), |a, s| a.join(s))).ok()) };
        play(rf, &have)?
    };
    crate::difficulty::merge(late, outs);
    Ok(())
}

pub fn scaled(entry: u32, old: usize, new: usize) -> Res<u32> {
    if old == 0 {
        return Err(Error::Format("camera views: an empty file has no size rule"));
    }
    let n: u64 = (entry as u64 * new as u64).div_ceil(old as u64) + SIZE_MARGIN;
    u32::try_from(rst::align(n)).map_err(|_| Error::Format("camera views: the size does not fit"))
}

fn grow_entry(base: &Rst, t: &mut Rst, f: &str, a: usize, b: usize) -> Res<usize> {
    if b <= a {
        return Ok(0);
    }
    let e: u32 = base.get(f).ok_or_else(|| Error::Msg(format!("camera views: the size table has no {f}")))?;
    let want: u32 = scaled(e, a, b)?;
    if t.get(f).is_none_or(|cur| cur < want) {
        t.set_size(f, want)?;
        return Ok(1);
    }
    Ok(0)
}

fn len_of(es: &[E], f: &str) -> usize {
    sarc::get(es, f).map(|e| e.data.len()).unwrap_or(0)
}

pub fn play_size(rf: &mut Rf, t: &mut Rst) -> Res<usize> {
    let base: Rst = rst::load(rf)?;
    let raw: Vec<u8> = rf.read_zs(PACK)?;
    let was: Vec<E> = sarc::parse(&raw)?;
    let ear: Vec<u8> = ear_of(rf)?;
    let now: Vec<E> = sarc::parse(&patch_pack(&raw, &ear)?)?;
    if sarc::get(&now, EAR_FILE).is_some() && base.get(EAR_FILE).is_none() {
        return Err(Error::Format("camera views: the size table has no entry for the listener preset"));
    }
    let mut n: usize = 0;
    for f in [GRAPH, camera_sets::FILE, LISTENER] {
        n += grow_entry(&base, t, f, len_of(&was, f), len_of(&now, f))?;
    }
    for fd in &FADES {
        let raw_fade: Vec<u8> = rf.read_zs(fd.pack)?;
        let old: Vec<E> = sarc::parse(&raw_fade)?;
        let new: Vec<E> = sarc::parse(&patch_fade_pack(&raw_fade, fd)?)?;
        n += grow_entry(&base, t, fd.file, len_of(&old, fd.file), len_of(&new, fd.file))?;
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::build::LINKED;
    use crate::ainb::Input;
    use crate::difficulty::hook::SWITCH;

    fn game() -> Option<Rf> {
        let p: std::path::PathBuf = std::env::var_os("OOTRR_ROMFS").map(std::path::PathBuf::from)?;
        Rf::open(&p).ok()
    }

    fn patched(rf: &mut Rf) -> Vec<E> {
        let raw: Vec<u8> = rf.read_zs(PACK).unwrap();
        let ear: Vec<u8> = ear_of(rf).unwrap();
        sarc::parse(&patch_pack(&raw, &ear).unwrap()).unwrap()
    }

    fn graphs(rf: &mut Rf) -> (Ainb, Ainb) {
        let raw: Vec<u8> = sarc::get(&sarc::parse(&rf.read_zs(PACK).unwrap()).unwrap(), GRAPH).unwrap().data.clone();
        (Ainb::parse(&raw).unwrap(), Ainb::parse(&patch_graph(&raw).unwrap()).unwrap())
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct World {
        mode: i32,
        ready: i32,
        frames: i32,
        pitch: f32,
        right: bool,
        left: bool,
        event: bool,
    }

    fn at(mode: i32, pitch: f32) -> World {
        World { mode, ready: mode, frames: 0, pitch, right: false, left: false, event: false }
    }

    fn kids(a: &Ainb, i: usize) -> Vec<usize> {
        a.params[i].group(2).iter().map(|p| p.a as usize).collect()
    }

    fn two(a: &Ainb, i: usize) -> (usize, usize) {
        let v: Vec<usize> = kids(a, i);
        assert_eq!(v.len(), 2, "{v:?}");
        (v[0], v[1])
    }

    fn input(g: &Ainb, i: usize, k: usize, n: &str) -> Input {
        g.input(k, g.find_in(i, k, n).unwrap()).unwrap()
    }

    fn int(g: &Ainb, i: usize, w: &World) -> i32 {
        if g.el_name(i) == ADD_S32 {
            return int(g, input(g, i, 0, "InputA").src as usize, w) + g.in_s32(i, "InputB").unwrap();
        }
        assert_eq!(g.el_name(i), GET_S32);
        match g.prop_str(i, "BlackboardKey").unwrap() {
            MODE_KEY => w.mode,
            READY_KEY => w.ready,
            HOLD_KEY => w.frames,
            k => panic!("{k}"),
        }
    }

    fn tilt(g: &Ainb, i: usize, w: &World) -> f32 {
        assert_eq!(g.el_name(i), PARTS_OF);
        let from: usize = input(g, i, VEC, "Vector").src as usize;
        assert_eq!(g.el_name(from), NORMALIZE);
        let sub: usize = input(g, from, VEC, "Vector3f").src as usize;
        assert_eq!(g.el_name(sub), SUB);
        let (a, b): (Input, Input) = (input(g, sub, VEC, "InputA"), input(g, sub, VEC, "InputB"));
        assert_eq!(a.src, b.src);
        assert_eq!(g.el_name(a.src as usize), CAMERA);
        assert_eq!((a.plug, b.plug), (CAMERA_POS, CAMERA_AT), "position minus target");
        sine(w.pitch)
    }

    fn truth(g: &Ainb, i: usize, w: &World) -> bool {
        let via = |n: &str| -> bool {
            let x: Input = input(g, i, 1, n);
            let from: usize = x.src as usize;
            if g.el_name(from) == CHECK {
                return match x.plug as usize {
                    LS => w.left,
                    RS => w.right,
                    p => panic!("button {p}"),
                };
            }
            assert_eq!(x.plug, 0);
            truth(g, from, w)
        };
        let base = || -> f32 { f32::from_le_bytes(input(g, i, F32, "F32Base").val[..4].try_into().unwrap()) };
        let linked = || -> f32 {
            let x: Input = input(g, i, F32, "F32");
            assert_eq!(x.plug, Y);
            tilt(g, x.src as usize, w)
        };
        match g.el_name(i) {
            EVENT => w.event,
            LESS_S32 => int(g, input(g, i, 0, "S32").src as usize, w) < g.in_s32(i, "S32Base").unwrap(),
            INVERT => !via("Bool"),
            CONJUNCTION => via("ValueA") && via("ValueB"),
            LESS => linked() < base(),
            LESS_EQUAL => linked() <= base(),
            EQUAL_S32 => int(g, input(g, i, 0, "S32").src as usize, w) == g.in_s32(i, "S32Base").unwrap(),
            n => panic!("{n}"),
        }
    }

    fn pick(g: &Ainb, from: usize, w: &World) -> usize {
        let mut i: usize = from;
        while g.el_type(i) == SWITCH {
            let (yes, no): (usize, usize) = two(g, i);
            i = if truth(g, input(g, i, 1, "Input").src as usize, w) { yes } else { no };
        }
        i
    }

    fn run(g: &Ainb, from: usize, w: &mut World) {
        let i: usize = pick(g, from, w);
        if g.el_type(i) == PARALLEL {
            for k in kids(g, i) {
                run(g, k, w);
            }
            return;
        }
        match (g.el_name(i), g.prop_str(i, "BlackboardKey")) {
            (SET_S32, Some(MODE_KEY)) => w.mode = g.in_s32(i, "S32").unwrap(),
            (SET_S32, Some(READY_KEY)) => w.ready = g.in_s32(i, "S32").unwrap(),
            (SET_S32, Some(HOLD_KEY)) => {
                let x: Input = input(g, i, 0, "S32");
                w.frames = if x.src < 0 { g.in_s32(i, "S32").unwrap() } else { int(g, x.src as usize, w) };
            }
            (IDLE, _) => {}
            x => panic!("{x:?}"),
        }
    }

    fn plug_of(g: &Ainb, name: &str) -> usize {
        let (sw, _): (usize, usize) = normal_plug(g).unwrap();
        g.params[sw].group(2).iter().find(|p| g.s(p.b) == name).unwrap().a as usize
    }

    fn walk_parts(g: &Ainb) -> (usize, usize, usize) {
        let (_, walk): (usize, usize) = two(g, plug_of(g, NORMAL));
        let (start, shown): (usize, usize) = two(g, walk);
        let (chain, gate): (usize, usize) = two(g, shown);
        (start, chain, gate)
    }

    fn step(g: &Ainb, w: &World) -> World {
        let mut out: World = *w;
        let (start, _, gate): (usize, usize, usize) = walk_parts(g);
        if w.mode == LEAD_AT {
            run(g, kids(g, root(g).unwrap())[ROOT_KIDS], &mut out);
            run(g, start, &mut out);
        } else {
            run(g, gate, &mut out);
        }
        out
    }

    fn set_shown(g: &Ainb, plug: &str, mode: i32) -> String {
        let i: usize = pick(g, plug_of(g, plug), &at(mode, 0.0));
        let i: usize = if g.el_type(i) == PARALLEL { pick(g, walk_parts(g).1, &at(mode, 0.0)) } else { i };
        g.in_str(i, NAMES[0]).unwrap().to_string()
    }

    fn held(g: &Ainb, from: World, pitch: f32, ticks: usize) -> World {
        let mut w: World = World { pitch, ..from };
        for _ in 0..ticks {
            w = step(g, &w);
        }
        w
    }

    fn press(g: &Ainb, from: World, left: bool, ticks: usize) -> World {
        let down: World = held(g, World { right: true, left, ..from }, from.pitch, ticks);
        step(g, &World { right: false, left: false, ..down })
    }

    #[test]
    fn feat_only_first_person_and_one_overhead_view_are_added() {
        assert_eq!(MODES, [FIRST, FOLLOW]);
        assert_eq!(SETS.len(), 10);
        assert!(SETS.iter().all(|s| !["RadiusFar", "LatFar"].contains(&s.name)), "the held overhead sets are gone");
        for text in [TIP, NOTE] {
            assert!(!text.contains("cycle") && !text.contains("Locked") && !text.contains("held"), "{text}");
        }
        assert!(LOCK_LAT_MIN_AUTO > OVER_OUT, "Z-targeting stays above the height that leaves Overhead");
    }

    #[test]
    fn feat_the_tilt_rules_run_beside_the_walking_view_with_sound_links() {
        let Some(mut rf) = game() else {
            return;
        };
        let (old, new): (Ainb, Ainb) = graphs(&mut rf);
        assert!(audit(&new).is_empty());
        let (r, was): (usize, usize) = (root(&new).unwrap(), root(&old).unwrap());
        assert_eq!(kids(&new, r)[..ROOT_KIDS], kids(&old, was), "the root keeps its children");
        assert_eq!(kids(&new, r).len(), ROOT_KIDS + 1);
        for n in [CAMERA, EVENT, ADD_S32] {
            assert_eq!(new.find_els(n).len(), old.find_els(n).len() + 1, "{n}");
        }
        for n in ["QueryCameraGetGameCameraDirectionZ", "QuerySelectS32ByBool"] {
            assert_eq!(new.find_els(n).len(), old.find_els(n).len(), "{n}");
        }
        let (start, _, _): (usize, usize, usize) = walk_parts(&new);
        assert_eq!((new.prop_str(start, "BlackboardKey"), new.in_s32(start, "S32")), (Some(READY_KEY), Some(UNREADY)));
        let sets: Vec<usize> = new.find_els(SET_S32).into_iter().filter(|i| *i >= old.els.len()).collect();
        assert_eq!(sets.len(), 12, "four rules, six stick writes, the entry and the lead-in");
        for s in sets {
            assert_eq!(new.prop_bool(s, "ExecuteOnce"), Some(s == start), "only the entry write is made once");
        }
        assert_eq!([0, 1, 2, 3].map(|m| set_shown(&new, NORMAL, m)), [NORMAL, "Crawl", FIRST_NAME, FOLLOW_NAME]);
        for n in LOCK_PLUGS {
            assert_eq!(set_shown(&new, n, FIRST_AT), FIRST_NAME, "{n}");
            assert_eq!(set_shown(&new, n, OVER_AT), if n == KEEP_PLUG { FOLLOW_NAME } else { LOCK_NAME }, "{n}");
        }
        for (n, _) in aim_targets(&old).unwrap() {
            assert_eq!([FIRST_AT, OVER_AT].map(|m| set_shown(&new, n, m)), [EYE_AIM_NAME, OVER_AIM_NAME], "{n}");
        }
        let mut links: usize = 0;
        for i in old.els.len()..new.els.len() {
            for k in 0..6 {
                for id in new.input_ids(i, k) {
                    let x: Input = new.input(k, id).unwrap();
                    if x.src < 0 {
                        continue;
                    }
                    let from: usize = x.src as usize;
                    let word: u32 = new.out_word(from, k, x.plug as usize).unwrap();
                    assert_ne!(word & LINKED, 0, "{} is read from {} but not marked", new.el_name(i), new.el_name(from));
                    if k == VEC {
                        assert!(new.params[from].group(0).iter().any(|p| p.a as usize == i && new.s(p.b) == new.s(word & 0x3fff_ffff)), "{} does not list {}", new.el_name(from), new.el_name(i));
                    }
                    links += 1;
                }
            }
        }
        assert!(links > 60, "{links}");
    }

    #[test]
    fn feat_tilting_moves_into_overhead_and_back_without_flicker() {
        let Some(mut rf) = game() else {
            return;
        };
        let g: Ainb = graphs(&mut rf).1;
        for p in -89..=89 {
            let p: f32 = p as f32;
            let go = |m: i32| -> i32 { step(&g, &at(m, p)).mode };
            assert_eq!(go(USUAL_AT), if p >= OVER_IN { OVER_AT } else { USUAL_AT }, "usual at {p}");
            assert_eq!(go(LEAD_AT), FIRST_AT, "lead-in at {p}");
            assert_eq!(go(FIRST_AT), FIRST_AT, "first-person at {p}");
            assert_eq!(go(OVER_AT), if p <= OVER_OUT { USUAL_AT } else { OVER_AT }, "overhead at {p}");
            for m in [USUAL_AT, FIRST_AT, OVER_AT] {
                let settled: World = held(&g, at(m, p), p, 5);
                assert_eq!(held(&g, settled, p, 20), settled, "a still camera at {p} from view {m} settles");
            }
        }
        let over: World = held(&g, at(USUAL_AT, 10.0), 65.0, 5);
        assert_eq!((over.mode, over.ready), (OVER_AT, OVER_AT));
        let left: World = held(&g, over, 46.0, 5);
        assert_eq!((left.mode, left.ready), (USUAL_AT, OVER_AT));
        assert_eq!(held(&g, left, 65.0, 5).mode, USUAL_AT, "no bounce back into overhead");
        let armed: World = held(&g, left, 44.0, 5);
        assert_eq!(held(&g, armed, 65.0, 5).mode, OVER_AT, "overhead opens again once the camera has come down");
    }

    #[test]
    fn bug_wall_pitch_never_triggers_first_person() {
        let Some(mut rf) = game() else {
            return;
        };
        let g: Ainb = graphs(&mut rf).1;
        for p in -89..=59 {
            for ready in [UNREADY, USUAL_AT, FIRST_AT, OVER_AT] {
                let mut w: World = World { ready, ..at(USUAL_AT, p as f32) };
                for tick in 0..60 {
                    w = step(&g, &w);
                    assert_eq!((w.mode, w.frames), (USUAL_AT, 0), "at {p} from ready {ready}, tick {tick}");
                }
            }
        }
    }

    #[test]
    fn bug_reenter_overhead_after_first_person_exit() {
        let Some(mut rf) = game() else {
            return;
        };
        let g: Ainb = graphs(&mut rf).1;
        let over: World = held(&g, at(USUAL_AT, 10.0), 65.0, 5);
        assert_eq!(over.mode, OVER_AT);
        let first: World = press(&g, over, false, 30);
        assert_eq!(first.mode, FIRST_AT);
        let usual: World = held(&g, press(&g, first, false, 5), 10.0, 5);
        assert_eq!(usual.mode, USUAL_AT);
        assert_eq!(held(&g, usual, 65.0, 5).mode, OVER_AT);
    }

    #[test]
    fn feat_coming_back_to_walking_or_a_cutscene_never_changes_the_view() {
        let Some(mut rf) = game() else {
            return;
        };
        let g: Ainb = graphs(&mut rf).1;
        for (m, past, clear) in [(USUAL_AT, 80.0, 5.0), (OVER_AT, 0.0, 55.0)] {
            let mut back: World = at(m, past);
            run(&g, walk_parts(&g).0, &mut back);
            assert_eq!(back.ready, UNREADY);
            assert_eq!(held(&g, back, past, 10), back, "back at {past} in view {m}");
            let armed: World = held(&g, back, clear, 1);
            assert_eq!((armed.mode, armed.ready), (m, m));
            assert_ne!(held(&g, armed, past, 1).mode, m);
            let scene: World = World { event: true, ..at(m, past) };
            assert_eq!(held(&g, scene, past, 10), scene, "a cutscene at {past} in view {m}");
        }
    }

    #[test]
    fn feat_hold_rs_enters_first_person_and_tap_rs_stays_vanilla_or_exits() {
        let Some(mut rf) = game() else {
            return;
        };
        let g: Ainb = graphs(&mut rf).1;
        for n in 1..HOLD_FRAMES as usize {
            let w: World = at(USUAL_AT, 10.0);
            assert_eq!(press(&g, w, false, n), w, "a {n} frame tap changes nothing in the usual view");
        }
        for (m, p) in [(USUAL_AT, 10.0), (OVER_AT, 55.0), (OVER_AT, 89.0)] {
            let full: World = held(&g, World { right: true, ..at(m, p) }, p, HOLD_FRAMES as usize);
            assert_eq!((full.mode, full.frames), (m, HOLD_FRAMES), "not yet");
            let lead: World = step(&g, &full);
            assert_eq!((lead.mode, lead.frames), (LEAD_AT, HOLD_FRAMES + 1));
            let first: World = step(&g, &lead);
            assert_eq!((first.mode, first.ready), (FIRST_AT, UNREADY));
            assert_eq!(held(&g, first, p, 200), first, "holding on does not enter again");
            let up: World = press(&g, at(m, p), false, 30);
            assert_eq!((up.mode, up.frames), (FIRST_AT, 0), "letting go stays in first-person");
        }
        for (m, p) in [(FIRST_AT, 0.0), (OVER_AT, 55.0), (OVER_AT, 89.0)] {
            for ready in [UNREADY, m] {
                for event in [false, true] {
                    for n in [1, 5, HOLD_FRAMES as usize - 1] {
                        let w: World = World { ready, event, ..at(m, p) };
                        let out: World = press(&g, w, false, n);
                        assert_eq!((out.mode, out.frames), (USUAL_AT, 0), "{n} frames from {w:?}");
                        assert_eq!(held(&g, out, p, 10).mode, USUAL_AT, "the tap is not undone while the camera is still at {p}");
                    }
                }
            }
        }
        let mut w: World = World { right: true, ..at(FIRST_AT, 0.0) };
        for _ in 0..60 {
            w = step(&g, &w);
            assert_eq!(w.mode, FIRST_AT, "a long hold in first-person does not play the way in again");
        }
        assert_eq!(step(&g, &World { right: false, ..w }).mode, FIRST_AT);
        for (m, p) in [(USUAL_AT, 10.0), (FIRST_AT, 0.0), (OVER_AT, 55.0)] {
            for n in [1, 5, 60] {
                assert_eq!(press(&g, at(m, p), true, n), at(m, p), "both sticks for {n} frames in view {m}");
            }
            let early: World = held(&g, World { right: true, ..at(m, p) }, p, 5);
            let joined: World = step(&g, &World { left: true, ..early });
            assert_eq!((joined.mode, joined.frames), (m, 0), "the left stick joining cancels the press");
        }
    }

    fn reads_hold(g: &Ainb, i: usize) -> bool {
        g.prop_str(i, "BlackboardKey") == Some(HOLD_KEY) && g.el_name(i) == GET_S32 || [0, 1, 2].iter().any(|k| g.input_ids(i, *k).into_iter().filter_map(|id| usize::try_from(g.input(*k, id).unwrap().src).ok()).any(|from| reads_hold(g, from)))
    }

    fn writes_hold(g: &Ainb, i: usize, before: bool) -> bool {
        assert!(!before || !reads_hold(g, i), "{} reads the frame count after a write", g.el_name(i));
        if g.el_type(i) == SWITCH {
            let (yes, no): (usize, usize) = two(g, i);
            let (a, b): (bool, bool) = (writes_hold(g, yes, before), writes_hold(g, no, before));
            return a || b;
        }
        if g.el_type(i) == PARALLEL {
            return kids(g, i).into_iter().fold(before, |done, k| writes_hold(g, k, done));
        }
        before || g.el_name(i) == SET_S32 && g.prop_str(i, "BlackboardKey") == Some(HOLD_KEY)
    }

    #[test]
    fn feat_the_frame_count_is_read_before_it_is_written() {
        let Some(mut rf) = game() else {
            return;
        };
        let (old, g): (Ainb, Ainb) = graphs(&mut rf);
        let new = |n: &str| -> Vec<usize> { g.find_els(n).into_iter().filter(|i| *i >= old.els.len()).collect() };
        let [mask] = new(MASK)[..] else { panic!("expected one mask node") };
        let sent: Vec<&str> = g.params[mask].group(0).iter().map(|p| g.s(p.b)).collect();
        assert_eq!(sent, [HOLD_MASK], "only the held buttons are read");
        assert_eq!(new(CHECK).len(), 1);
        assert_eq!(new(GET_S32).into_iter().filter(|i| g.prop_str(*i, "BlackboardKey") == Some(HOLD_KEY)).count(), 1, "the count is read by one node");
        let (_, _, gate): (usize, usize, usize) = walk_parts(&g);
        assert!(writes_hold(&g, gate, false));
    }

    #[test]
    fn feat_the_usual_view_and_overhead_can_reach_the_tilt_that_leaves_them() {
        let Some(mut rf) = game() else {
            return;
        };
        let es: Vec<E> = patched(&mut rf);
        let t: &[u8] = &sarc::get(&es, camera_sets::FILE).unwrap().data;
        let num = |set: &str, k: &str| -> f32 { f32::from_bits(camera_sets::values_in(t, set).unwrap().into_iter().find(|x| x.0 == k).unwrap().2) };
        for s in ["Normal", "Normal_Child"] {
            assert!(num(s, "LatMax") > OVER_IN, "{s} reaches overhead");
            assert!(num(s, "Lat") < ARM_HIGH, "{s} rests clear of it");
        }
        for s in [FOLLOW_NAME, FOLLOW_CHILD] {
            assert!(num(s, "LatMin") < OVER_OUT && OVER_OUT < num(s, "Lat") && num(s, "LatMax") > OVER_IN, "{s}");
        }
    }

    #[test]
    fn patches_real_pack_and_audits_cleanly() {
        let Some(mut rf) = game() else {
            return;
        };
        let es: Vec<E> = patched(&mut rf);
        let g: Ainb = Ainb::parse(&sarc::get(&es, GRAPH).unwrap().data).unwrap();
        assert!(audit(&g).is_empty());
        assert_eq!(g.params[root(&g).unwrap()].group(2).len(), ROOT_KIDS + 1);
        let (sw, _): (usize, usize) = normal_plug(&g).unwrap();
        for lock_name in LOCK_PLUGS {
            assert!(g.params[sw].group(2).iter().any(|p| g.s(p.b) == lock_name), "missing {lock_name}");
        }
        let names: Vec<String> = camera_sets::names(&sarc::get(&es, camera_sets::FILE).unwrap().data).unwrap();
        for s in SETS {
            assert!(names.iter().any(|n| n == s.name), "missing set {}", s.name);
        }
    }

    fn has(keys: &[(&str, V)], k: &str, v: V) -> bool {
        keys.iter().any(|x| x.0 == k && x.1 == v)
    }

    #[test]
    fn shield_keys_keep_each_view_while_z_targeting() {
        assert!(has(&OVER_FOLLOW, "ShieldControlRadiusMin", V::F(OVER_NEAR)));
        assert!(has(&OVER_FOLLOW, "ShieldControlRadiusMax", V::F(OVER_FAR)));
        for k in ["ShieldControlLngOfsMax", "LngPlayerShieldMoveRate", "LatPlayerShieldMoveRate", "ShieldControlAngleApproachRatio", "IdealLatApproarchRatioMove", "IdealLatApproarchRatioStop", "IdealLatSpeedMpfMaxMove", "IdealLatSpeedMpfMaxStop"] {
            assert!(!OVER_FOLLOW.iter().any(|x| x.0 == k), "{k} stays vanilla in Overhead");
        }
        assert!(has(&OVER_LOCK, "RadiusNear", V::F(LOCK_NEAR)));
        assert!(has(&OVER_LOCK, "RadiusFar", V::F(LOCK_FAR)));
        assert_eq!((LOCK_LAT_MAX, LOCK_FAR), (OVER_HIGH, OVER_FAR), "Z-targeting can stay as high and as far as Overhead");
        for k in ["LatMax", "LatMaxAuto"] {
            assert!(has(&OVER_LOCK, k, V::F(OVER_HIGH)), "{k}");
        }
        for k in ["NoChangeManualModeOnCameraReset", "IsCameraResetTrigOnly"] {
            assert!(has(&OVER_FOLLOW, k, V::B(true)), "{k}");
        }
        for k in ["ResetSpeed", "LngCus"] {
            assert!(!OVER_FOLLOW.iter().any(|x| x.0 == k), "{k} stays vanilla in Overhead");
        }
        assert!(has(&EYE_FAST, "ShieldControlRadiusMin", V::F(0.0)));
        assert!(has(&EYE_FAST, "ShieldControlRadiusMax", V::F(0.0)));
        assert!(has(&EYE_AIM, "RadiusMin", V::F(EYE_AIM_RADIUS)));
        assert!(has(&EYE_AIM, "RadiusMax", V::F(EYE_AIM_RADIUS)));
        assert!(has(&EYE_AIM, "SetupLatForAuto", V::F(0.0)));
        assert!(has(&EYE_AIM, "SetupLatOffsetForAuto", V::F(0.0)));
        assert!(has(&OVER_AIM, "RadiusMin", V::F(AIM_NEAR)));
        for m in MODES {
            assert!(SETS.iter().any(|s| s.name == m.aim[0]) && SETS.iter().any(|s| s.name == m.aim[1]));
        }
    }

    fn fade_file(center: Node) -> Vec<u8> {
        let shape: Node = Node::Map(vec![(HEIGHT.to_string(), Node::F32(1.8)), (CENTER.to_string(), center), ("Radius".to_string(), Node::F32(0.5))]);
        Byml { root: Node::Map(vec![(GEOMETRY.to_string(), Node::Arr(vec![shape]))]), version: 7, big: false }.write().unwrap()
    }

    #[test]
    fn the_fade_shape_shrinks_with_a_map_or_list_centre() {
        let map: Vec<u8> = fade_file(Node::Map(vec![("X".to_string(), Node::F32(0.0)), ("Y".to_string(), Node::F32(0.9)), ("Z".to_string(), Node::F32(0.0))]));
        let list: Vec<u8> = fade_file(Node::Arr(vec![Node::F32(0.0), Node::F32(0.9), Node::F32(0.0)]));
        for raw in [map, list] {
            assert_eq!(fade_of(&raw).unwrap(), (1.8, 0.9));
            let out: Vec<u8> = patch_fade(&raw, 0.9, 0.45).unwrap();
            assert_eq!(fade_of(&out).unwrap(), (0.9, 0.45));
            let y: Byml = Byml::parse(&out).unwrap();
            let shape: &Node = &y.root.get(GEOMETRY).unwrap().as_arr().unwrap()[0];
            assert_eq!(shape.get("Radius"), Some(&Node::F32(0.5)), "the rest of the shape is kept");
        }
        let flat: Vec<u8> = Byml { root: Node::Map(vec![(GEOMETRY.to_string(), Node::Arr(vec![Node::Map(vec![(CENTER.to_string(), Node::Arr(vec![Node::F32(0.0); 3]))])]))]), version: 7, big: false }.write().unwrap();
        assert!(patch_fade(&flat, 0.9, 0.45).is_err(), "a shape with no height is refused");
    }

    #[test]
    fn every_new_set_names_only_keys_its_base_has() {
        let Some(mut rf) = game() else {
            return;
        };
        let es: Vec<E> = sarc::parse(&rf.read_zs(PACK).unwrap()).unwrap();
        let t: &[u8] = &sarc::get(&es, camera_sets::FILE).unwrap().data;
        for s in SETS {
            let have: Vec<String> = camera_sets::values_in(t, s.base).unwrap().into_iter().map(|x| x.0).collect();
            let missing: Vec<&str> = s.keys.iter().map(|k| k.0).filter(|k| !have.iter().any(|h| h == k)).collect();
            assert!(missing.is_empty(), "{} is based on {} which has no {missing:?}; it has {have:?}", s.name, s.base);
        }
        let out: Vec<E> = patched(&mut rf);
        let nt: &[u8] = &sarc::get(&out, camera_sets::FILE).unwrap().data;
        let read = |set: &str, k: &str| -> u32 { camera_sets::values_in(nt, set).unwrap().into_iter().find(|x| x.0 == k).unwrap().2 };
        assert_eq!(read(FOLLOW_NAME, "ShieldControlRadiusMin"), OVER_NEAR.to_bits());
        assert_eq!(read(FOLLOW_CHILD, "ShieldControlRadiusMax"), OVER_FAR.to_bits());
        assert_eq!(read(LOCK_CHILD, "LatMinAuto"), LOCK_LAT_MIN_AUTO.to_bits());
        assert_eq!(read(FIRST_NAME, "ShieldControlRadiusMax"), 0f32.to_bits());
        assert_eq!(read(OVER_AIM_CHILD, "RadiusMin"), AIM_NEAR.to_bits());
        assert_eq!(read(EYE_AIM_NAME, "RadiusMax"), EYE_AIM_RADIUS.to_bits());
    }

    #[test]
    fn z_targeting_and_aiming_follow_every_mode() {
        let Some(mut rf) = game() else {
            return;
        };
        let vanilla: Vec<E> = sarc::parse(&rf.read_zs(PACK).unwrap()).unwrap();
        let v: Ainb = Ainb::parse(&sarc::get(&vanilla, GRAPH).unwrap().data).unwrap();
        let aims: Vec<(&str, usize)> = aim_targets(&v).unwrap();
        let skipped: Vec<&str> = AIM_PLUGS.iter().copied().filter(|n| !aims.iter().any(|x| x.0 == *n)).collect();
        eprintln!("aim plugs wrapped: {aims:?}, left vanilla: {skipped:?}");
        assert!(aims.iter().any(|x| x.0 == AIM_MUST));
        let es: Vec<E> = patched(&mut rf);
        let g: Ainb = Ainb::parse(&sarc::get(&es, GRAPH).unwrap().data).unwrap();
        let lock_nodes: usize = MODES.iter().filter(|m| m.lock.is_some()).count() * (LOCK_PLUGS.len() - 1);
        let chases: usize = MODES.len() + 1 + LOCK_PLUGS.len() * MODES.len() - lock_nodes;
        assert_eq!(g.find_els(CHASE).len(), v.find_els(CHASE).len() + chases, "every chase lock-on plug wrapped");
        assert_eq!(g.find_els(LOCK_ON).len(), v.find_els(LOCK_ON).len() + lock_nodes, "Overhead follow lock-on plugs use ExecutePlayerCameraLockOn");
        assert_eq!(g.find_els(AIM).len(), v.find_els(AIM).len() + aims.len() * MODES.len());
        let (sw, _): (usize, usize) = normal_plug(&g).unwrap();
        for (n, el) in &aims {
            let p: &Plug = g.params[sw].group(2).iter().find(|p| g.s(p.b) == *n).unwrap();
            assert_ne!(p.a as usize, *el, "{n} is wrapped");
        }
        let firsts: Vec<usize> = g.find_els(CHASE).into_iter().filter(|i| g.in_str(*i, NAMES[0]) == Some(FIRST_NAME)).collect();
        assert_eq!(firsts.len(), 1 + LOCK_PLUGS.len());
        for i in firsts {
            assert!(g.el_atts(i).iter().all(|j| g.att_str(*j, PRESET) != Some(EAR)), "first-person keeps the sound where it was");
        }
        let follow_chases: usize = g.find_els(CHASE).into_iter().filter(|i| g.in_str(*i, NAMES[0]) == Some(FOLLOW_NAME) && g.el_atts(*i).iter().any(|j| g.att_str(*j, PRESET) == Some(EAR))).count();
        assert_eq!(follow_chases, 2, "Overhead follow walk + Keep copies hear from above");
        let follow_locks: usize = g.find_els(LOCK_ON).into_iter().filter(|i| g.in_str(*i, NAMES[0]) == Some(LOCK_NAME) && g.el_atts(*i).iter().any(|j| g.att_str(*j, PRESET) == Some(EAR))).count();
        assert_eq!(follow_locks, LOCK_PLUGS.len() - 1, "every Overhead follow LockOn copy hears from above");
        let eye_aims: usize = g.find_els(AIM).into_iter().filter(|i| g.in_str(*i, NAMES[0]) == Some(EYE_AIM_NAME)).count();
        assert_eq!(eye_aims, aims.len());
    }

    #[test]
    fn the_player_fade_shrinks_in_both_player_packs_and_nothing_else_changes() {
        let Some(mut rf) = game() else {
            return;
        };
        for f in FADES {
            let raw: Vec<u8> = rf.read_zs(f.pack).unwrap();
            let old: Vec<E> = sarc::parse(&raw).unwrap();
            let new: Vec<E> = sarc::parse(&patch_fade_pack(&raw, &f).unwrap()).unwrap();
            assert_eq!(old.len(), new.len());
            let was: (f32, f32) = fade_of(&sarc::get(&old, f.file).unwrap().data).unwrap();
            eprintln!("{} fade was {was:?}", f.pack);
            assert_ne!(was, (f.height, f.center));
            assert_eq!(fade_of(&sarc::get(&new, f.file).unwrap().data).unwrap(), (f.height, f.center));
            for e in &new {
                if e.name != f.file {
                    assert_eq!(e.data, sarc::get(&old, &e.name).unwrap().data, "{} {}", f.pack, e.name);
                }
            }
        }
    }

    #[test]
    fn rejects_double_patch() {
        let Some(mut rf) = game() else {
            return;
        };
        let raw: Vec<u8> = rf.read_zs(PACK).unwrap();
        let es: Vec<E> = sarc::parse(&raw).unwrap();
        let g: &[u8] = &sarc::get(&es, GRAPH).unwrap().data;
        let once: Vec<u8> = patch_graph(g).unwrap();
        assert!(patch_graph(&once).is_err());
    }

    #[test]
    fn the_setting_keeps_its_number_and_id_and_is_off_by_default() {
        let sch: &crate::settings::Schema = crate::settings::schema();
        let s: &crate::settings::Setting = sch.settings.iter().find(|x| x.id == SETTING).unwrap();
        assert_eq!(s.num, NUM);
        assert_eq!(s.label, "Enhanced Camera");
        assert_eq!(s.default, crate::settings::Value::Bool(false));
        assert!(!crate::settings::Settings::default().flag(SETTING).unwrap());
    }
}
