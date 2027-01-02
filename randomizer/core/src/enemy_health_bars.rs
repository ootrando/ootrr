pub mod dark;
pub mod item;
pub mod look;

use std::collections::BTreeMap as BM;

use crate::ainb::build::{Spec, QUERY};
use crate::ainb::{audit, Ainb, Plug};
use crate::bfres;
use crate::byml::{Byml, Node};
use crate::cow_clone::rows::heap;
use crate::custom_enemies::pack::{self, actor_file, current, pack_of, read_z, Tables};
use crate::difficulty::backup::{feed, flag, switch, MAT33, MAT34, PLACE, SPLIT, WAKE};
use crate::difficulty::fairy::GET;
use crate::difficulty::hook::PARALLEL;
use crate::difficulty::regen::{counter, IDLE};
use crate::difficulty::spawn::{ADD_S32, LESS_S32, PICK_S32, SCALE, SUM};
use crate::enhanced_camera::EQUAL_S32;
use crate::error::{Error as E, Res};
use crate::flow_locations::dict_id;
use crate::modpack::Pack;
use crate::pickup_pack::rows::{self, HEAP};
use crate::pickup_pack::sizes::{file_size, pack_size};
use crate::pickup_pack::PACK_DICT;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::sarc::{self, Entry};
use crate::settings::{Setting, Settings as St};
use crate::song_models::NAMES;
use crate::staging::Out;
use crate::zs;

pub const NUM: u16 = 772;
pub const SETTING: &str = "enemy_health_bars";
pub const NOTE: &str = "Shows up to 3 rows of 10 small hearts above Navi while Z-targeting an enemy. Each heart is 4 health.";

pub const HEART_BASE: &str = "Shop_Heart";
pub const HEART_CLASS: &str = "Ootrr_HpHeart";
pub const DARK_CLASS: &str = "Ootrr_HpHeartDark";
pub const NAVI: &str = "Npc_Navi";
pub const NAVI_PACK: &str = "Pack/Actor/Npc_Navi.pack.zs";
pub const NAVI_UTILITY: &str = "AI/Navi.utility.root.ainb";
pub const NAVI_HOLDER: &str = "Component/ActorHolderParam/Npc_Navi_HpBars.game__component__ActorHolderParam.bgyml";

pub const ROWS: i32 = 3;
pub const PER_ROW: i32 = 10;
pub const HEART_HP: i32 = 4;
pub const HEART_SCALE: f32 = 0.29;
pub const HEART_STEP: f32 = 0.095 * (HEART_SCALE / 0.24);
pub const ROW_Y: [f32; 3] = [0.35, 0.235, 0.12];
pub const LINE_Z: f32 = 0.2;
pub const LOCKON_DELAY: f32 = 0.32;
pub const FRAME_RATE: f32 = 60.0;
pub const DEPENDENCY: u32 = 3_707_532_803;
pub const KEPT_WITH_HOLDER: u32 = 122_156_233;
pub const NAVI_HEAP_EXTRA: i32 = 0x80000;
pub const BONE: &str = "Skl_Root";
pub const NAVI_BONE: &str = "Root";
pub const ROT_Y_ONLY_TRANS: i32 = 1;

#[derive(Debug, Clone, Copy)]
pub struct Strip {
    pub key: &'static str,
    pub class: &'static str,
    pub fmdb: &'static str,
    pub hearts: i32,
    pub quarters: i32,
    pub per_row: i32,
    pub lit: bool,
}

impl Strip {
    pub fn model(&self) -> String {
        format!("Component/ModelInfo/{}.engine__component__ModelInfo.bgyml", self.fmdb)
    }

    pub fn held(&self) -> i32 {
        if self.quarters > 0 { 1 } else { self.per_row * ROWS }
    }
}

pub const STRIPS: [Strip; 9] = [
    Strip { key: "HpLit4", class: "Ootrr_HpHeart4", fmdb: "Obj_Ootrr_HpLit4", hearts: 4, quarters: 0, per_row: 2, lit: true },
    Strip { key: "HpLit2", class: "Ootrr_HpHeart2", fmdb: "Obj_Ootrr_HpLit2", hearts: 2, quarters: 0, per_row: 1, lit: true },
    Strip { key: "HpLit", class: HEART_CLASS, fmdb: look::LIT1_FMDB, hearts: 1, quarters: 0, per_row: 1, lit: true },
    Strip { key: "HpQ3", class: "Ootrr_HpHeartQ3", fmdb: "Obj_Ootrr_HpQrt3", hearts: 1, quarters: 3, per_row: 0, lit: true },
    Strip { key: "HpQ2", class: "Ootrr_HpHeartQ2", fmdb: "Obj_Ootrr_HpQrt2", hearts: 1, quarters: 2, per_row: 0, lit: true },
    Strip { key: "HpQ1", class: "Ootrr_HpHeartQ1", fmdb: "Obj_Ootrr_HpQrt1", hearts: 1, quarters: 1, per_row: 0, lit: true },
    Strip { key: "HpDark4", class: "Ootrr_HpHeartDark4", fmdb: "Obj_Ootrr_HpDrk4", hearts: 4, quarters: 0, per_row: 2, lit: false },
    Strip { key: "HpDark2", class: "Ootrr_HpHeartDark2", fmdb: "Obj_Ootrr_HpDrk2", hearts: 2, quarters: 0, per_row: 1, lit: false },
    Strip { key: "HpDark", class: DARK_CLASS, fmdb: dark::FMDB, hearts: 1, quarters: 0, per_row: 1, lit: false },
];

const ATTN_NODE: usize = 59;
const LOCKON_BOOL: usize = 44;
const ENEMY_ATTN_NODE: usize = 45;
const AFFILIATION_ENEMY: i32 = 1;
const CHECK_NAME: &str = "QueryCheckActorFileName";
const SELLER: &str = "Enemy_Scrub_Business";
const SUB_S32: &str = "QueryMathSubS32";
const UPDATE_PAR: usize = 6;
const LIFE_BY_ACTOR: &str = "QueryLifeGetLifeByActor";
const PICK_F32: &str = "QuerySelectF32ByBool";
const MAKE_VEC: &str = "QueryMathMakeVector3fFromXYZ";
const CAMERA: &str = "QueryCameraGetGameCameraWorldPosition";
const SUB_VEC: &str = "QueryMathSubVector3f";
const TO_LOCAL: &str = "QueryMathVec3fMulByInvActorMatrix";
const FORWARD_ROT: &str = "QueryMathMakeRotFromForward";
const ELEMENTS: &str = "QueryMathVector3fGetElements";
const ATAN2: &str = "QueryMathAtan2F32";
const DEGREES: &str = "QueryMathrad2deg";
const ROTATE: &str = "QueryMathRotateMat33FAndVector3f";
const LE_SEL: &str = "SelectorMathLessOrEqualS32";
const SLEEP: &str = "OneShotActorHolderRequestSleep";
const BIND_HOLDER: &str = "OneShotModelBindSetBindActorHolder";
const ACTOR_LINK: &str = "game::actor::ActorLinkBase";
const OVER: &str = "bb::OverwriteParam";
const STRIP_COMPS: [&str; 5] = ["AIInfoRef", "PhysicsRef", "SensorHitRef", "PouchContentRef", "EventMemberRef"];
const BYML_VER: u16 = 7;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Off,
    Junk,
    Key,
    On,
}

impl Mode {
    pub fn on(self) -> bool {
        self != Mode::Off
    }

    pub fn shuffled(self) -> bool {
        matches!(self, Mode::Junk | Mode::Key)
    }

    pub fn key(self) -> bool {
        self == Mode::Key
    }

    pub fn gate(self) -> Option<&'static str> {
        self.shuffled().then_some(item::FLAG)
    }

    pub fn notes(self) -> Vec<String> {
        match self {
            Mode::Off => Vec::new(),
            Mode::On => vec![NOTE.to_string()],
            Mode::Junk | Mode::Key => vec![NOTE.to_string(), item::NOTE.to_string()],
        }
    }
}

pub fn setting() -> Setting {
    Setting::choice(NUM, SETTING, "world", "Enemy Health Bars", "off")
        .tip(NOTE)
        .opt("off", "None", "Enemies show no health bar.")
        .wire_code(0)
        .opt("junk", "Junk Item", "Adds Health Sight to the item pool in small chests.")
        .wire_code(2)
        .opt("key", "Key Item", "Adds Health Sight to the item pool in big chests.")
        .wire_code(3)
        .opt("on", "Start With", "Shows small hearts above Navi while Z-targeting an enemy from the start.")
        .wire_code(1)
}

pub fn read(s: &St, bad: &mut Vec<String>) -> Mode {
    match s.text(SETTING) {
        Ok("off") => Mode::Off,
        Ok("junk") => Mode::Junk,
        Ok("key") => Mode::Key,
        Ok("on") => Mode::On,
        Ok(v) => {
            bad.push(format!("{SETTING} is {v}, which is not a known choice"));
            Mode::Off
        }
        Err(e) => {
            bad.push(e.to_string());
            Mode::Off
        }
    }
}

fn vec3_bytes(x: f32, y: f32, z: f32) -> Vec<u8> {
    [x, y, z].iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn vec3_node(x: f32, y: f32, z: f32) -> Node {
    Node::Map(vec![("X".to_string(), Node::F32(x)), ("Y".to_string(), Node::F32(y)), ("Z".to_string(), Node::F32(z))])
}

fn s32_bytes(v: i32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}

fn str_bytes(a: &mut Ainb, s: &str) -> Vec<u8> {
    a.pool.add(s).to_le_bytes().to_vec()
}

fn par(a: &mut Ainb, seed: &str, kids: &[usize]) -> Res<usize> {
    let mut s: Spec = Spec::composite(PARALLEL, seed).prop(0, "EndPolicy", vec![0; 4]).prop(0, "ResultPolicy", vec![0; 4]);
    for k in kids {
        s = s.kid(*k, "");
    }
    a.add_node(&s)
}

fn move_int_plug_to_group5(a: &mut Ainb, el: usize, from: usize, name: &str) -> Res<()> {
    let want: u32 = a.pool.add(name);
    let p: &mut crate::ainb::Param = a.params.get_mut(el).ok_or(E::Format("enemy health bars: missing selector"))?;
    let at: usize = p.group(0).iter().position(|pl| pl.a as usize == from && pl.b == want).ok_or(E::Format("enemy health bars: missing S32 input plug"))?;
    p.remove_plug(0, at)?;
    let at5: usize = p.pl[5][0] as usize;
    p.add_plug(5, at5, Plug { a: from as u32, b: want, extra: Vec::new() })?;
    Ok(())
}

fn line_x(i: i32, count: i32, step: f32) -> f32 {
    (i as f32 - (count - 1) as f32 * 0.5) * step
}

fn full_row_pos(s: &Strip, i: i32) -> [f32; 3] {
    if s.quarters > 0 {
        return [line_x(0, PER_ROW, HEART_STEP), ROW_Y[0], LINE_Z];
    }
    let first: f32 = match s.hearts {
        4 => (i % s.per_row * 4) as f32 + 1.5,
        2 => 8.5,
        _ => 8.0,
    };
    [line_x(0, PER_ROW, HEART_STEP) + first * HEART_STEP, ROW_Y[(i / s.per_row) as usize], LINE_Z]
}

fn strip_bind_settings(s: &Strip) -> Node {
    let mut list: Vec<Node> = Vec::with_capacity(s.held() as usize);
    for i in 0..s.held() {
        let [x, y, z]: [f32; 3] = full_row_pos(s, i);
        list.push(Node::Map(vec![
            ("BoneName".to_string(), Node::Str(NAVI_BONE.to_string())),
            ("ModelBindType".to_string(), Node::I32(ROT_Y_ONLY_TRANS)),
            ("RotOffset".to_string(), vec3_node(0.0, 0.0, 0.0)),
            ("TransOffset".to_string(), vec3_node(x, y, z)),
        ]));
    }
    Node::Arr(list)
}

fn hold_setting(s: &Strip) -> Node {
    Node::Map(vec![
        ("Actor".to_string(), Node::Str(format!("Work/Actor/{}.engine__actor__ActorParam.gyml", s.class))),
        ("DependencyWithHolder".to_string(), Node::U32(DEPENDENCY)),
        ("IsAutoRecreate".to_string(), Node::Bool(true)),
        ("IsCreateFirstWithHolder".to_string(), Node::Bool(true)),
        ("IsEnableCancelSleepWithHolder".to_string(), Node::Bool(true)),
        ("IsEnableModelAlphaFadeIn".to_string(), Node::Bool(false)),
        ("IsEnableSleepDeleteWithHolder".to_string(), Node::Bool(true)),
        ("IsModelBind".to_string(), Node::Bool(true)),
        ("MaxActors".to_string(), Node::I32(s.held())),
        ("ModelBindSettings".to_string(), strip_bind_settings(s)),
        ("ResidentTypeIfAlsoHolder".to_string(), Node::U32(KEPT_WITH_HOLDER)),
    ])
}

pub fn holder_param_bytes() -> Res<Vec<u8>> {
    let mut settings: Node = Node::Map(Vec::new());
    for s in &STRIPS {
        settings.set(s.key, hold_setting(s));
    }
    let y: Byml = Byml { root: Node::Map(vec![("ActorHoldSettings".to_string(), settings)]), version: BYML_VER, big: false };
    y.write()
}

pub fn build_heart_pack(base: &[Entry], class: &str) -> Res<Vec<Entry>> {
    let base_item: &Entry = sarc::get(base, "Actor/Shop_Item_Base.engine__actor__ActorParam.bgyml").ok_or(E::Format("enemy health bars: Shop_Heart pack has no Shop_Item_Base"))?;
    let shop_heart: &Entry = sarc::get(base, "Actor/Shop_Heart.engine__actor__ActorParam.bgyml").ok_or(E::Format("enemy health bars: Shop_Heart pack has no Shop_Heart actor"))?;
    let yb: Byml = Byml::parse(&base_item.data)?;
    let yh: Byml = Byml::parse(&shop_heart.data)?;
    let mut merged: Node = Node::Map(Vec::new());
    if let Some(Node::Map(entries)) = yb.root.get("Components") {
        for (k, v) in entries {
            if !STRIP_COMPS.contains(&k.as_str()) {
                merged.set(k, v.clone());
            }
        }
    }
    if let Some(Node::Map(entries)) = yh.root.get("Components") {
        for (k, v) in entries {
            if !STRIP_COMPS.contains(&k.as_str()) {
                merged.set(k, v.clone());
            }
        }
    }
    let actor_byml: Byml = Byml { root: Node::Map(vec![("Components".to_string(), merged)]), version: BYML_VER, big: false };
    let mut out: Vec<Entry> = base.iter().filter(|e| !e.name.starts_with("Actor/")).cloned().collect();
    out.push(Entry { name: actor_file(class), data: actor_byml.write()? });
    Ok(out)
}

fn below(a: &mut Ainb, tag: &str, src: (usize, i16), limit: i32) -> Res<usize> {
    let less: usize = a.add_node(&Spec::query(LESS_S32, tag).linked(0, "S32", src.0, src.1).constant(0, "S32Base", s32_bytes(limit)).out(1, "Bool"))?;
    move_int_plug_to_group5(a, less, src.0, "S32")?;
    Ok(less)
}

fn larger(a: &mut Ainb, tag: &str, x: (usize, i16), y: (usize, i16)) -> Res<usize> {
    let less: usize = a.add_node(&Spec::query(LESS_S32, &format!("{tag} less")).linked(0, "S32", x.0, x.1).linked(0, "S32Base", y.0, y.1).out(1, "Bool"))?;
    move_int_plug_to_group5(a, less, x.0, "S32")?;
    move_int_plug_to_group5(a, less, y.0, "S32Base")?;
    let pick: usize = a.add_node(&Spec::query(PICK_S32, &format!("{tag} pick")).linked(0, "FalseValue", x.0, x.1).linked(0, "TrueValue", y.0, y.1).linked(1, "Bool", less, 0).out(0, "S32"))?;
    move_int_plug_to_group5(a, pick, x.0, "FalseValue")?;
    move_int_plug_to_group5(a, pick, y.0, "TrueValue")?;
    Ok(pick)
}

fn stepped(a: &mut Ainb, tag: &str, src: (usize, i16), steps: &[(i32, f32)], last: f32) -> Res<usize> {
    let mut at: Option<usize> = None;
    for (limit, v) in steps.iter().rev() {
        let ask: usize = below(a, &format!("{tag} below {limit}"), src, *limit)?;
        let seed: String = format!("{tag} pick {limit}");
        let s: Spec = Spec::query(PICK_F32, &seed).linked(1, "Bool", ask, 0).constant(2, "A", v.to_le_bytes().to_vec());
        let s: Spec = match at {
            Some(n) => s.linked(2, "B", n, 0),
            None => s.constant(2, "B", last.to_le_bytes().to_vec()),
        };
        at = Some(a.add_node(&s.out(2, "F32"))?);
    }
    at.ok_or(E::Format("enemy health bars: a value has no steps"))
}

fn counted(a: &mut Ainb, tag: &str, src: (usize, i16), steps: &[(i32, i32)], last: i32) -> Res<usize> {
    let mut at: Option<usize> = None;
    for (limit, v) in steps.iter().rev() {
        let ask: usize = below(a, &format!("{tag} below {limit}"), src, *limit)?;
        let seed: String = format!("{tag} pick {limit}");
        let s: Spec = Spec::query(PICK_S32, &seed);
        let s: Spec = match at {
            Some(n) => s.linked(0, "FalseValue", n, 0),
            None => s.constant(0, "FalseValue", s32_bytes(last)),
        };
        let pick: usize = a.add_node(&s.constant(0, "TrueValue", s32_bytes(*v)).linked(1, "Bool", ask, 0).out(0, "S32"))?;
        if let Some(n) = at {
            move_int_plug_to_group5(a, pick, n, "FalseValue")?;
        }
        at = Some(pick);
    }
    at.ok_or(E::Format("enemy health bars: a count has no steps"))
}

fn plus(a: &mut Ainb, tag: &str, x: usize, y: usize) -> Res<usize> {
    let n: usize = a.add_node(&Spec::query(ADD_S32, tag).linked(0, "InputA", x, 0).linked(0, "InputB", y, 0).out(0, "Result"))?;
    move_int_plug_to_group5(a, n, x, "InputA")?;
    move_int_plug_to_group5(a, n, y, "InputB")?;
    Ok(n)
}

fn minus(a: &mut Ainb, tag: &str, x: (usize, i16), y: (usize, i16)) -> Res<usize> {
    let n: usize = a.add_node(&Spec::query(SUB_S32, tag).linked(0, "InputA", x.0, x.1).linked(0, "InputB", y.0, y.1).out(0, "Result"))?;
    move_int_plug_to_group5(a, n, x.0, "InputA")?;
    move_int_plug_to_group5(a, n, y.0, "InputB")?;
    Ok(n)
}

fn full_cells(a: &mut Ainb, tag: &str, hp: (usize, i16), row: i32) -> Res<usize> {
    let base: i32 = row * PER_ROW * HEART_HP;
    let steps: Vec<(i32, i32)> = (0..PER_ROW).map(|n| (base + (n + 1) * HEART_HP, n)).collect();
    counted(a, tag, hp, &steps, PER_ROW)
}

fn row_cells(a: &mut Ainb, tag: &str, hp: (usize, i16), row: i32) -> Res<usize> {
    let base: i32 = row * PER_ROW * HEART_HP;
    let steps: Vec<(i32, i32)> = (0..PER_ROW).map(|n| (base + n * HEART_HP + 1, n)).collect();
    counted(a, tag, hp, &steps, PER_ROW)
}

fn row_start(a: &mut Ainb, tag: &str, row: usize, cells: usize) -> Res<(usize, Option<usize>)> {
    let s: Spec = Spec::query(MAKE_VEC, tag);
    let (s, x_opt): (Spec, Option<usize>) = if row == 0 {
        let lefts: Vec<(i32, f32)> = (1..PER_ROW).map(|n| (n + 1, line_x(0, n, HEART_STEP))).collect();
        let x: usize = stepped(a, &format!("{tag} left"), (cells, 0), &lefts, line_x(0, PER_ROW, HEART_STEP))?;
        (s.linked(2, "X", x, 0), Some(x))
    } else {
        (s.constant(2, "X", line_x(0, PER_ROW, HEART_STEP).to_le_bytes().to_vec()), None)
    };
    let zero: Vec<u8> = 0.0f32.to_le_bytes().to_vec();
    let v: usize = a.add_node(&s.constant(2, "Y", zero.clone()).constant(2, "Z", zero).out(4, "Vector3f"))?;
    Ok((v, x_opt))
}

fn row_push(a: &mut Ainb, tag: &str, ray: usize, y: f32) -> Res<usize> {
    let push: usize = a.add_node(&Spec::query(SUM, &format!("{tag} push")).linked(4, "InputA", ray, 0).constant(4, "InputB", vec3_bytes(0.0, y, 0.0)).out(4, "Result"))?;
    feed(a, ray, push, "Vector")?;
    Ok(push)
}

fn feed_line(a: &mut Ainb, line: usize, to: usize) -> Res<()> {
    let out: &str = if a.el_name(line) == SUM { "Result" } else { "Vector3f" };
    feed(a, line, to, out)
}

fn along(a: &mut Ainb, tag: &str, line: usize, x: f32) -> Res<usize> {
    let spot: usize = a.add_node(&Spec::query(SUM, &format!("{tag} spot")).linked(4, "InputA", line, 0).constant(4, "InputB", vec3_bytes(x, 0.0, 0.0)).out(4, "Result"))?;
    feed_line(a, line, spot)?;
    Ok(spot)
}

fn along_by(a: &mut Ainb, tag: &str, line: usize, count: usize, hearts: &[(i32, f32)], last: f32) -> Res<usize> {
    let steps: Vec<(i32, f32)> = hearts.iter().map(|(limit, n)| (*limit, n * HEART_STEP)).collect();
    let x: usize = stepped(a, &format!("{tag} x"), (count, 0), &steps, last * HEART_STEP)?;
    let zero: Vec<u8> = 0.0f32.to_le_bytes().to_vec();
    let by: usize = a.add_node(&Spec::query(MAKE_VEC, &format!("{tag} by")).linked(2, "X", x, 0).constant(2, "Y", zero.clone()).constant(2, "Z", zero).out(4, "Vector3f"))?;
    let spot: usize = a.add_node(&Spec::query(SUM, &format!("{tag} spot")).linked(4, "InputA", line, 0).linked(4, "InputB", by, 0).out(4, "Result"))?;
    feed_line(a, line, spot)?;
    feed_line(a, by, spot)?;
    Ok(spot)
}

#[derive(Clone, Copy)]
struct Facing {
    navi: usize,
    turn: usize,
    angles: usize,
    ray: usize,
}

struct Slot {
    tag: String,
    key: &'static str,
    idx: i32,
    spot: usize,
    push: usize,
    face: Facing,
}

fn to_local(a: &mut Ainb, tag: &str, away: usize, level: bool) -> Res<usize> {
    let mut s: Spec = Spec::node(TO_LOCAL, tag)
        .prop(1, "CalcOnXZPlane", flag(level))
        .prop(1, "NormalizeResult", flag(true))
        .prop(1, "OnlyUseActorRot", flag(true))
        .prop(1, "OutputOnlyOnEnter", flag(false))
        .linked(4, "Input", away, 0)
        .out(4, "Result");
    s.role = QUERY;
    let n: usize = a.add_node(&s)?;
    feed(a, away, n, "Result")?;
    Ok(n)
}

fn face_camera(a: &mut Ainb, navi: usize) -> Res<Facing> {
    let camera: usize = a.add_node(&Spec::query(CAMERA, "ootrr hp camera").spare(1, "IsValid").spare(4, "DIrZ").out(4, "Position"))?;
    let away: usize = a.add_node(&Spec::query(SUB_VEC, "ootrr hp to camera").linked(4, "InputA", camera, 1).linked(4, "InputB", navi, 0).out(4, "Result"))?;
    feed(a, camera, away, "Position")?;
    feed(a, navi, away, "Translation")?;
    let line: usize = to_local(a, "ootrr hp camera line", away, false)?;
    let ray: usize = a.add_node(&Spec::query(SCALE, "ootrr hp camera ray").constant(2, "F32", LINE_Z.to_le_bytes().to_vec()).linked(4, "Vector", line, 0).out(4, "Vector"))?;
    feed(a, line, ray, "Result")?;
    let side: usize = to_local(a, "ootrr hp camera side", away, true)?;
    let turn: usize = a.add_node(&Spec::query(FORWARD_ROT, "ootrr hp turn").linked(4, "Vector", side, 0).out_ptr("Mat33F", MAT33))?;
    feed(a, side, turn, "Result")?;
    let parts: usize = a.add_node(&Spec::query(ELEMENTS, "ootrr hp side parts").linked(4, "Vector", side, 0).out(2, "f32_X").spare(2, "f32_Y").out(2, "f32_Z"))?;
    feed(a, side, parts, "Result")?;
    let yaw: usize = a.add_node(&Spec::query(ATAN2, "ootrr hp yaw").linked(2, "InputA", parts, 2).linked(2, "InputB", parts, 0).out(2, "Result"))?;
    let degrees: usize = a.add_node(&Spec::query(DEGREES, "ootrr hp degrees").linked(2, "F32", yaw, 0).out(2, "F32"))?;
    let zero: Vec<u8> = 0.0f32.to_le_bytes().to_vec();
    let angles: usize = a.add_node(&Spec::query(MAKE_VEC, "ootrr hp angles").constant(2, "X", zero.clone()).linked(2, "Y", degrees, 0).constant(2, "Z", zero).out(4, "Vector3f"))?;
    Ok(Facing { navi, turn, angles, ray })
}

fn sleep(a: &mut Ainb, tag: &str, key: &str, idx: Option<i32>) -> Res<usize> {
    let k: Vec<u8> = str_bytes(a, key);
    a.add_node(
        &Spec::node(SLEEP, tag)
            .prop(1, "ExecuteEveryFrame", flag(false))
            .prop(1, "IsForeachActor", flag(idx.is_none()))
            .constant(0, "Index", s32_bytes(idx.unwrap_or(0)))
            .constant(3, "Key", k),
    )
}

fn show(a: &mut Ainb, s: &Slot) -> Res<usize> {
    let tag: &str = &s.tag;
    let (key, bone): (Vec<u8>, Vec<u8>) = (str_bytes(a, s.key), str_bytes(a, NAVI_BONE));
    let wake: usize = a.add_node(
        &Spec::node(WAKE, &format!("{tag} wake"))
            .prop(1, "ExecuteEveryFrame", flag(true))
            .prop(1, "IsForeachActor", flag(false))
            .constant(0, "Index", s32_bytes(s.idx))
            .constant(3, "Key", key.clone())
            .linked(4, "Pos", s.face.navi, 0)
            .constant(4, "Scale", vec3_bytes(HEART_SCALE, HEART_SCALE, HEART_SCALE))
            .idle_ptr("OverwriteParam", OVER)
            .idle_ptr("Rot", MAT33),
    )?;
    feed(a, s.face.navi, wake, "Translation")?;
    let turned: usize = a.add_node(&Spec::query(ROTATE, &format!("{tag} turned")).linked(4, "Vector", s.spot, 0).linked_ptr("Mat33F", MAT33, s.face.turn).out(4, "Vector"))?;
    feed_line(a, s.spot, turned)?;
    feed(a, s.face.turn, turned, "Mat33F")?;
    let placed: usize = a.add_node(&Spec::query(SUM, &format!("{tag} placed")).linked(4, "InputA", turned, 0).linked(4, "InputB", s.push, 0).out(4, "Result"))?;
    feed(a, turned, placed, "Vector")?;
    feed(a, s.push, placed, "Result")?;
    let bind: usize = a.add_node(
        &Spec::node(BIND_HOLDER, &format!("{tag} bind"))
            .prop(1, "ExecuteEveryFrame", flag(true))
            .constant(0, "ActorHolderIndex", s32_bytes(s.idx))
            .constant(3, "ActorHolderKey", key)
            .constant(3, "BindBoneName", bone)
            .linked(4, "RotOffset", s.face.angles, 0)
            .linked(4, "TransOffset", placed, 0),
    )?;
    feed(a, s.face.angles, bind, "Vector3f")?;
    feed(a, placed, bind, "Result")?;
    par(a, &format!("{tag} show"), &[wake, bind])
}

fn at_most(a: &mut Ainb, tag: &str, src: (usize, i16), limit: i32, yes: usize, no: usize) -> Res<usize> {
    let sel: usize = a.add_node(
        &Spec::node(LE_SEL, tag)
            .prop(1, "NoChangeWhenChildIsBusy", flag(false))
            .prop(1, "SelectChildOnEnterOnly", flag(false))
            .linked(0, "S32", src.0, src.1)
            .constant(0, "S32Base", s32_bytes(limit))
            .kid(yes, "if_true")
            .kid(no, "if_false"),
    )?;
    move_int_plug_to_group5(a, sel, src.0, "S32")?;
    Ok(sel)
}

fn slot_gate(a: &mut Ainb, s: &Slot, count: usize, limit: i32) -> Res<usize> {
    let on: usize = show(a, s)?;
    let off: usize = sleep(a, &format!("{} sleep", s.tag), s.key, Some(s.idx))?;
    at_most(a, &format!("{} gate", s.tag), (count, 0), limit, off, on)
}

fn run(a: &mut Ainb, tag: &str, lit: bool, row: i32, count: usize, (line, push): (usize, usize), face: Facing) -> Res<Vec<usize>> {
    let fours: usize = counted(a, &format!("{tag} fours"), (count, 0), &[(4, 0), (8, 4)], 8)?;
    let past_fours: usize = minus(a, &format!("{tag} past fours"), (count, 0), (fours, 0))?;
    let twos: usize = counted(a, &format!("{tag} twos"), (past_fours, 0), &[(2, 0)], 2)?;
    let past_twos: usize = minus(a, &format!("{tag} past twos"), (past_fours, 0), (twos, 0))?;
    let mut gates: Vec<usize> = Vec::new();
    for s in STRIPS.iter().filter(|s| s.quarters == 0 && s.lit == lit) {
        for i in 0..s.per_row {
            let name: String = format!("{tag} {} {i}", s.key);
            let (spot, by, limit): (usize, usize, i32) = match s.hearts {
                4 => (along(a, &name, line, (i as f32 * 4.0 + 1.5) * HEART_STEP)?, count, i * 4 + 3),
                2 => (along_by(a, &name, line, count, &[(4, 0.5), (8, 4.5)], 8.5)?, past_fours, 1),
                _ => (along_by(a, &name, line, count, &[(2, 0.0), (4, 2.0), (6, 4.0), (8, 6.0)], 8.0)?, past_twos, 0),
            };
            let slot: Slot = Slot { tag: name, key: s.key, idx: row * s.per_row + i, spot, push, face };
            gates.push(slot_gate(a, &slot, by, limit)?);
        }
    }
    Ok(gates)
}

fn partial_gates(a: &mut Ainb, life: usize, fulls: &[usize], lits: &[usize], row0_x: usize, face: Facing) -> Res<Vec<usize>> {
    let f01: usize = plus(a, "ootrr hp full 01", fulls[0], fulls[1])?;
    let full_all: usize = plus(a, "ootrr hp full all", f01, fulls[2])?;
    let l01: usize = plus(a, "ootrr hp lit 01", lits[0], lits[1])?;
    let lit_all: usize = plus(a, "ootrr hp lit all", l01, lits[2])?;
    let has_part: usize = minus(a, "ootrr hp has part", (lit_all, 0), (full_all, 0))?;
    let two_full: usize = plus(a, "ootrr hp two full", full_all, full_all)?;
    let four_full: usize = plus(a, "ootrr hp four full", two_full, two_full)?;
    let rem_raw: usize = minus(a, "ootrr hp rem raw", (life, 1), (four_full, 0))?;
    let no_part: usize = below(a, "ootrr hp no part", (has_part, 0), 1)?;
    let quarters: usize = a.add_node(&Spec::query(PICK_S32, "ootrr hp quarters").linked(0, "FalseValue", rem_raw, 0).constant(0, "TrueValue", s32_bytes(0)).linked(1, "Bool", no_part, 0).out(0, "S32"))?;
    move_int_plug_to_group5(a, quarters, rem_raw, "FalseValue")?;
    let in_r0: usize = below(a, "ootrr hp part in r0", (full_all, 0), PER_ROW)?;
    let in_r1: usize = below(a, "ootrr hp part in r1", (full_all, 0), 2 * PER_ROW)?;
    let left_ten: Vec<u8> = line_x(0, PER_ROW, HEART_STEP).to_le_bytes().to_vec();
    let part_x0: usize = a.add_node(&Spec::query(PICK_F32, "ootrr hp part x0").linked(2, "A", row0_x, 0).constant(2, "B", left_ten).linked(1, "Bool", in_r0, 0).out(2, "F32"))?;
    let part_y1: usize = a.add_node(&Spec::query(PICK_F32, "ootrr hp part y1").constant(2, "A", ROW_Y[1].to_le_bytes().to_vec()).constant(2, "B", ROW_Y[2].to_le_bytes().to_vec()).linked(1, "Bool", in_r1, 0).out(2, "F32"))?;
    let part_y: usize = a.add_node(&Spec::query(PICK_F32, "ootrr hp part y").constant(2, "A", ROW_Y[0].to_le_bytes().to_vec()).linked(2, "B", part_y1, 0).linked(1, "Bool", in_r0, 0).out(2, "F32"))?;
    let zero: Vec<u8> = 0.0f32.to_le_bytes().to_vec();
    let part_base: usize = a.add_node(&Spec::query(MAKE_VEC, "ootrr hp part base").linked(2, "X", part_x0, 0).constant(2, "Y", zero.clone()).constant(2, "Z", zero.clone()).out(4, "Vector3f"))?;
    let part_drop: usize = a.add_node(&Spec::query(MAKE_VEC, "ootrr hp part drop").constant(2, "X", zero.clone()).linked(2, "Y", part_y, 0).constant(2, "Z", zero).out(4, "Vector3f"))?;
    let part_push: usize = a.add_node(&Spec::query(SUM, "ootrr hp part push").linked(4, "InputA", face.ray, 0).linked(4, "InputB", part_drop, 0).out(4, "Result"))?;
    feed(a, face.ray, part_push, "Vector")?;
    feed(a, part_drop, part_push, "Vector3f")?;
    let col_12: usize = a.add_node(&Spec::query(PICK_S32, "ootrr hp part col 12").linked(0, "FalseValue", fulls[2], 0).linked(0, "TrueValue", fulls[1], 0).linked(1, "Bool", in_r1, 0).out(0, "S32"))?;
    move_int_plug_to_group5(a, col_12, fulls[2], "FalseValue")?;
    move_int_plug_to_group5(a, col_12, fulls[1], "TrueValue")?;
    let part_col: usize = a.add_node(&Spec::query(PICK_S32, "ootrr hp part col").linked(0, "FalseValue", col_12, 0).linked(0, "TrueValue", fulls[0], 0).linked(1, "Bool", in_r0, 0).out(0, "S32"))?;
    move_int_plug_to_group5(a, part_col, col_12, "FalseValue")?;
    move_int_plug_to_group5(a, part_col, fulls[0], "TrueValue")?;
    let cols: Vec<(i32, f32)> = (1..PER_ROW).map(|n| (n, (n - 1) as f32)).collect();
    let part_spot: usize = along_by(a, "ootrr hp part", part_base, part_col, &cols, (PER_ROW - 1) as f32)?;
    let mut gates: Vec<usize> = Vec::new();
    for s in STRIPS.iter().filter(|s| s.quarters > 0) {
        let is_q: usize = a.add_node(&Spec::query(EQUAL_S32, &format!("ootrr hp is {}", s.key)).linked(0, "S32", quarters, 0).constant(0, "S32Base", s32_bytes(s.quarters)).out(1, "Bool"))?;
        move_int_plug_to_group5(a, is_q, quarters, "S32")?;
        let on: usize = show(a, &Slot { tag: format!("ootrr hp {}", s.key), key: s.key, idx: 0, spot: part_spot, push: part_push, face })?;
        let off: usize = sleep(a, &format!("ootrr hp {} sleep", s.key), s.key, Some(0))?;
        gates.push(a.add_node(&switch(&format!("ootrr hp {} gate", s.key), is_q, on, off))?);
    }
    Ok(gates)
}

fn sleep_every(a: &mut Ainb, tag: &str) -> Res<usize> {
    let mut kids: Vec<usize> = Vec::with_capacity(STRIPS.len());
    for s in &STRIPS {
        kids.push(sleep(a, &format!("{tag} {}", s.key), s.key, None)?);
    }
    par(a, tag, &kids)
}

fn found_gate(a: &mut Ainb, gate_flag: &str, shown: usize) -> Res<usize> {
    let key: Vec<u8> = str_bytes(a, gate_flag);
    let mut get: Spec = Spec::node(GET, "ootrr hp found")
        .prop(1, "DispError", flag(true))
        .prop(1, "OutputOnlyOnEnter", flag(false))
        .constant(0, "GameDataIndex", s32_bytes(-1))
        .constant(1, "IsDirect", flag(false))
        .constant(3, "GameDataFullName", key)
        .out(1, "Value");
    get.role = QUERY;
    let found: usize = a.add_node(&get)?;
    let hidden: usize = sleep_every(a, "ootrr hp not found sleep")?;
    a.add_node(&switch("ootrr hp found gate", found, shown, hidden))
}

fn after_navi_settles(a: &mut Ainb, shown: usize) -> Res<usize> {
    let asleep: usize = sleep_every(a, "ootrr hp settling sleep")?;
    let idle: usize = a.add_node(&Spec::node(IDLE, "ootrr hp settling idle"))?;
    let hidden: usize = par(a, "ootrr hp settling", &[asleep, idle])?;
    a.add_node(&counter("ootrr hp lock-on delay", LOCKON_DELAY * FRAME_RATE, false, hidden, shown))
}

pub fn patch_navi_utility(raw: &[u8], gate_flag: Option<&str>) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    if a.el_name(ATTN_NODE) != "QueryGetNaviAttentionInfo" || a.el_name(ENEMY_ATTN_NODE) != "QueryGetNaviAttentionInfo" || a.el_name(LOCKON_BOOL) != "QueryGenericMultiBool" || a.el_type(UPDATE_PAR) != PARALLEL {
        return Err(E::Format("enemy health bars: Navi.utility.root.ainb layout changed"));
    }
    let place: usize = a.add_node(&Spec::query(PLACE, "ootrr hp place").out_ptr("Mat34F", MAT34))?;
    let split: usize = a.add_node(&Spec::query(SPLIT, "ootrr hp split").linked_ptr("Matrix34f", MAT34, place).out(4, "Translation").spare_ptr("Rotation", MAT33))?;
    feed(&mut a, place, split, "Mat34F")?;
    let face: Facing = face_camera(&mut a, split)?;
    let life: usize = a.add_node(&Spec::query(LIFE_BY_ACTOR, "ootrr hp life").linked_ptr("Actor", ACTOR_LINK, ATTN_NODE).out(0, "Max").out(0, "Now"))?;
    feed(&mut a, ATTN_NODE, life, "ActorLink")?;
    let span: usize = larger(&mut a, "ootrr hp span", (life, 0), (life, 1))?;
    let mut gates: Vec<usize> = Vec::new();
    let mut fulls: Vec<usize> = Vec::with_capacity(ROWS as usize);
    let mut lits: Vec<usize> = Vec::with_capacity(ROWS as usize);
    let mut row0_x: Option<usize> = None;
    for row in 0..ROWS {
        let tag: String = format!("ootrr hp row {row}");
        let full: usize = full_cells(&mut a, &format!("{tag} full"), (life, 1), row)?;
        let lit: usize = row_cells(&mut a, &format!("{tag} lit"), (life, 1), row)?;
        let all: usize = row_cells(&mut a, &format!("{tag} all"), (span, 0), row)?;
        let lost: usize = minus(&mut a, &format!("{tag} lost"), (all, 0), (lit, 0))?;
        let (line, x_opt): (usize, Option<usize>) = row_start(&mut a, &tag, row as usize, all)?;
        if x_opt.is_some() {
            row0_x = x_opt;
        }
        let push: usize = row_push(&mut a, &tag, face.ray, ROW_Y[row as usize])?;
        let ends: Vec<(i32, f32)> = (0..PER_ROW).map(|n| (n + 1, n as f32)).collect();
        let lost_line: usize = along_by(&mut a, &format!("{tag} lost line"), line, lit, &ends, PER_ROW as f32)?;
        gates.extend(run(&mut a, &format!("{tag} lit run"), true, row, full, (line, push), face)?);
        gates.extend(run(&mut a, &format!("{tag} lost run"), false, row, lost, (lost_line, push), face)?);
        fulls.push(full);
        lits.push(lit);
    }
    let x0: usize = row0_x.ok_or(E::Format("enemy health bars: missing first row left edge"))?;
    gates.extend(partial_gates(&mut a, life, &fulls, &lits, x0, face)?);
    let active: usize = par(&mut a, "ootrr hp active", &gates)?;
    let not_enemy: usize = sleep_every(&mut a, "ootrr hp not enemy sleep")?;
    let aff_out: i16 = a.read_out(ENEMY_ATTN_NODE, 0, "Affiliation")?;
    let name: Vec<u8> = str_bytes(&mut a, SELLER);
    let seller: usize = a.add_node(&Spec::query(CHECK_NAME, "ootrr hp seller").constant(3, "ActorFileName", name).linked_ptr("Actor", ACTOR_LINK, ATTN_NODE).out(1, "Bool"))?;
    feed(&mut a, ATTN_NODE, seller, "ActorLink")?;
    let side: usize = a.add_node(&Spec::query(PICK_S32, "ootrr hp side").linked(0, "FalseValue", ENEMY_ATTN_NODE, aff_out).constant(0, "TrueValue", s32_bytes(0)).linked(1, "Bool", seller, 0).out(0, "S32"))?;
    move_int_plug_to_group5(&mut a, side, ENEMY_ATTN_NODE, "FalseValue")?;
    let is_enemy: usize = a.add_node(&Spec::query(EQUAL_S32, "ootrr hp is enemy").linked(0, "S32", side, 0).constant(0, "S32Base", s32_bytes(AFFILIATION_ENEMY)).out(1, "Bool"))?;
    move_int_plug_to_group5(&mut a, is_enemy, side, "S32")?;
    let settled: usize = after_navi_settles(&mut a, active)?;
    let enemy: usize = a.add_node(&switch("ootrr hp enemy", is_enemy, settled, not_enemy))?;
    let sleep_all: usize = sleep_every(&mut a, "ootrr hp sleep all")?;
    let lockon: usize = a.add_node(&switch("ootrr hp lockon", LOCKON_BOOL, enemy, sleep_all))?;
    let top: usize = match gate_flag {
        Some(f) => found_gate(&mut a, f, lockon)?,
        None => lockon,
    };
    let empty: u32 = a.pool.add("");
    let pos: usize = a.params[UPDATE_PAR].pl[2][0] as usize;
    a.params[UPDATE_PAR].add_plug(2, pos, Plug { a: top as u32, b: empty, extra: Vec::new() })?;
    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("enemy health bars: {}", bad.join(", "))));
    }
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out {
        return Err(E::Format("enemy health bars: written Navi utility graph does not round-trip"));
    }
    Ok(out)
}

pub fn patch_navi_pack(raw: &[u8], gate_flag: Option<&str>) -> Res<(Vec<u8>, usize)> {
    let mut es: Vec<Entry> = sarc::parse(raw)?;
    let holder_bytes: Vec<u8> = holder_param_bytes()?;
    let holder_len: usize = holder_bytes.len();
    sarc::set(&mut es, NAVI_HOLDER, holder_bytes);
    let actor_path: String = actor_file(NAVI);
    let actor_raw: Vec<u8> = sarc::get(&es, &actor_path).ok_or(E::Format("enemy health bars: Npc_Navi pack has no ActorParam"))?.data.clone();
    let mut ay: Byml = Byml::parse(&actor_raw)?;
    ay.root.get_mut("Components").ok_or(E::Format("enemy health bars: Npc_Navi has no Components"))?.set("ActorHolderRef", Node::Str(format!("?{NAVI_HOLDER}")));
    sarc::set(&mut es, &actor_path, ay.write()?);
    let util_raw: Vec<u8> = sarc::get(&es, NAVI_UTILITY).ok_or(E::Format("enemy health bars: Npc_Navi pack has no Navi.utility.root.ainb"))?.data.clone();
    let util_out: Vec<u8> = patch_navi_utility(&util_raw, gate_flag)?;
    sarc::set(&mut es, NAVI_UTILITY, util_out);
    Ok((sarc::write(&es)?, holder_len))
}

fn grow_navi_heap(info: &mut Byml) -> Res<()> {
    let cur: i32 = rows::own_heap(info, NAVI)?;
    let next: i32 = cur.checked_add(NAVI_HEAP_EXTRA).ok_or(E::Format("enemy health bars: Npc_Navi heap overflow"))?;
    let list: &mut Vec<Node> = info.root.as_arr_mut().ok_or(E::Format("enemy health bars: ActorInfo root is not an array"))?;
    let row: &mut Node = list.iter_mut().find(|r| rows::id(r) == Some(NAVI)).ok_or(E::Format("enemy health bars: ActorInfo has no Npc_Navi"))?;
    let v: Node = match row.get(HEAP) {
        Some(Node::U32(_)) => Node::U32(next.max(0) as u32),
        _ => Node::I32(next),
    };
    row.set(HEAP, v);
    Ok(())
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, mode: Mode) -> Res<pack::Made> {
    let mut m: pack::Made = pack::Made::default();
    let mut t: Tables = Tables::load(rf, have)?;
    let keys: BM<String, u64> = bfres::keys(&rf.read_zs(NAMES)?)?;
    let heart_bz: Vec<u8> = read_z(rf, have, &pack_of(HEART_BASE))?;
    let heart_braw: Vec<u8> = rf.zs.decompress(&heart_bz)?;
    let heart_base: Vec<Entry> = sarc::parse(&heart_braw)?;
    let heart_pid: u32 = dict_id(&heart_bz).unwrap_or(PACK_DICT);
    let near: Vec<(String, usize)> = heart_base.iter().map(|e| (e.name.clone(), e.data.len())).collect();
    for s in &STRIPS {
        let class: &str = s.class;
        let plain: Vec<Entry> = build_heart_pack(&heart_base, class)?;
        let own: [String; 2] = [actor_file(class), s.model()];
        let es: Vec<Entry> = look::wear(plain, class, &s.model(), s.fmdb)?;
        let more: Vec<(&str, Node)> = if s.fmdb != dark::FMDB {
            let l: look::Line = look::stage_strip(rf, rst, &mut m, &keys, s)?;
            look::strip_row(rows::need(&t.info, HEART_BASE, rows::ACTOR_INFO)?, s, &l)?
        } else {
            vec![("FmdbName", Node::Str(s.fmdb.to_string()))]
        };
        for f in own {
            let len: usize = sarc::get(&es, &f).ok_or(E::Format("enemy health bars: a heart pack lacks its own file"))?.data.len();
            m.sizes.push((f.clone(), file_size(rst, &near, &f, len)?));
        }
        let raw: Vec<u8> = sarc::write(&es)?;
        pack::packed(&mut m, class, &raw, heart_pid)?;
        pack::rows_by("enemy health bars", &mut t.info, &mut t.game, HEART_BASE, class, |own: i32| heap(own, heart_braw.len(), raw.len()), &more)?;
        pack::tags(&mut t.tag, HEART_BASE, class)?;
    }
    dark::stage(rf, rst, &keys, &mut m)?;

    let (navi_raw, navi_pid): (Vec<u8>, u32) = current(rf, have, NAVI_PACK)?;
    let navi_base: Vec<Entry> = sarc::parse(&navi_raw)?;
    let (navi_new, holder_len): (Vec<u8>, usize) = patch_navi_pack(&navi_raw, mode.gate())?;
    let navi_es: Vec<Entry> = sarc::parse(&navi_new)?;
    pack::grown(&mut m, rst, &navi_es, &[&navi_base]);
    m.sizes.push((NAVI_HOLDER.to_string(), pack_size(holder_len)?));
    m.outs.push(Out { path: NAVI_PACK.to_string(), z: zs::compress_raw(&navi_new, Some(navi_pid))?, old: navi_raw.len(), new: navi_new.len() });
    grow_navi_heap(&mut t.info)?;
    t.outs(&mut m.outs)?;
    Ok(m)
}

pub fn write(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>, mode: Mode) -> Res<usize> {
    pack::write_staged(rf, pk, rst, "enemy health bars: missing ResourceSizeTable", |rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, t: &Rst| stage(rf, have, t, mode))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell as RC;
    use std::collections::{BTreeMap as BM, BTreeSet as BS};
    use std::path::PathBuf as PB;

    use super::*;
    use crate::ainb::build::{Slot as Port, LINKED};
    use crate::ainb::Input;
    use crate::bombchu_bag::actor::{int, put3, RENDER_HEAP};
    use crate::difficulty::hook::SWITCH;
    use crate::difficulty::regen::TIMER;
    use crate::key_colors::look::model_file;
    use crate::pickup_pack::tag::{Table, TAG};
    use crate::settings::{Schema, Value, Vals};

    fn dump() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::env_os().map(PB::from)?;
        if p.is_dir() { Some(p) } else { None }
    }

    #[test]
    fn heart_pack_strips_ai_physics_and_sensor_without_touching_shared_paths() {
        let Some(dir) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&dir).unwrap();
        let base: Vec<Entry> = sarc::parse(&rf.read_zs(&pack_of(HEART_BASE)).unwrap()).unwrap();
        let es: Vec<Entry> = build_heart_pack(&base, HEART_CLASS).unwrap();
        let actor_entry: &Entry = sarc::get(&es, &actor_file(HEART_CLASS)).unwrap();
        let y: Byml = Byml::parse(&actor_entry.data).unwrap();
        let comps: &Node = y.root.get("Components").unwrap();
        for stripped in STRIP_COMPS {
            assert!(comps.get(stripped).is_none(), "{stripped} should be stripped");
        }
        assert!(comps.get("ModelInfoRef").is_some());
        assert!(comps.get("ModelBindRef").is_some());
        assert!(!es.iter().any(|e| e.name.contains("Shop_Item_Base.engine__actor__ActorParam")));
    }

    #[test]
    fn navi_utility_patch_passes_audit_and_round_trips() {
        assert!(NOTE.contains(&format!("{ROWS} rows of {PER_ROW}")) && NOTE.contains(&format!("{HEART_HP} health")));
        let Some(dir) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&dir).unwrap();
        let navi_raw: Vec<u8> = rf.read_zs(NAVI_PACK).unwrap();
        let (patched, holder_len): (Vec<u8>, usize) = patch_navi_pack(&navi_raw, None).unwrap();
        let es: Vec<Entry> = sarc::parse(&patched).unwrap();
        let util_len: usize = sarc::get(&es, NAVI_UTILITY).unwrap().data.len();
        assert!(holder_len > 0 && util_len > 0);
        let util: Ainb = Ainb::parse(&sarc::get(&es, NAVI_UTILITY).unwrap().data).unwrap();
        assert!(audit(&util).is_empty());
        assert_eq!(util.write().unwrap(), sarc::get(&es, NAVI_UTILITY).unwrap().data);
        assert!(util.find_els(GET).into_iter().all(|i| util.in_str(i, "GameDataFullName") != Some(item::FLAG)));
        assert_eq!(util.find_els(LIFE_BY_ACTOR).len(), 1);
        assert_eq!(util.find_els(LE_SEL).len(), HELD - 3);
        for name in [WAKE, BIND_HOLDER] {
            assert_eq!(util.find_els(name).len(), HELD, "{name}");
        }
        assert_eq!(util.find_els(SLEEP).len(), HELD + 3 * STRIPS.len());
        assert_eq!(util.find_els(SUB_S32).len(), 5 * ROWS as usize + 2);
        for s in &STRIPS {
            assert_eq!(util.find_els(WAKE).into_iter().filter(|i| util.in_str(*i, "Key") == Some(s.key)).count(), s.held() as usize, "{}", s.key);
        }
        for i in util.find_els(BIND_HOLDER) {
            assert_eq!(util.in_str(i, "BindBoneName"), Some("Root"));
        }
        let one = |name: &str| -> usize {
            let all: Vec<usize> = util.find_els(name);
            assert_eq!(all.len(), 1, "{name}");
            all[0]
        };
        let source = |i: usize, k: usize, name: &str| -> (String, String) {
            let x: Input = util.input(k, util.find_in(i, k, name).unwrap()).unwrap();
            let w: u32 = util.out_word(x.src as usize, k, x.plug as usize).unwrap();
            assert!(w & LINKED != 0, "node {i} {name} reads an output marked as read");
            (util.el_name(x.src as usize).to_string(), util.s(w & !LINKED).to_string())
        };
        let from = |i: usize, k: usize, name: &str, node: &str, out: &str| assert_eq!(source(i, k, name), (node.to_string(), out.to_string()), "node {i} {name}");
        let seller: usize = one(CHECK_NAME);
        from(seller, 5, "Actor", "QueryGetNaviAttentionInfo", "ActorLink");
        assert_eq!(util.input(5, util.find_in(seller, 5, "Actor").unwrap()).unwrap().src as usize, ATTN_NODE);
        from(one(SUB_VEC), 4, "InputA", CAMERA, "Position");
        from(one(SUB_VEC), 4, "InputB", SPLIT, "Translation");
        let locals: Vec<usize> = util.find_els(TO_LOCAL);
        assert_eq!(locals.iter().map(|i| level(&util, *i)).collect::<Vec<bool>>(), [false, true]);
        for i in &locals {
            from(*i, 4, "Input", SUB_VEC, "Result");
            for (name, on) in [("NormalizeResult", true), ("OnlyUseActorRot", true), ("OutputOnlyOnEnter", false)] {
                assert!(util.slots(*i)[0].iter().any(|p| p.name == name && p.val == flag(on)), "{name}");
            }
        }
        for (i, local) in [(one(SCALE), locals[0]), (one(FORWARD_ROT), locals[1]), (one(ELEMENTS), locals[1])] {
            from(i, 4, "Vector", TO_LOCAL, "Result");
            assert_eq!(util.input(4, util.find_in(i, 4, "Vector").unwrap()).unwrap().src as usize, local);
        }
        from(one(ATAN2), 2, "InputA", ELEMENTS, "f32_Z");
        from(one(ATAN2), 2, "InputB", ELEMENTS, "f32_X");
        from(one(DEGREES), 2, "F32", ATAN2, "Result");
        assert_eq!(util.find_els(ROTATE).len(), HELD);
        for i in util.find_els(ROTATE) {
            from(i, 5, "Mat33F", FORWARD_ROT, "Mat33F");
        }
        for i in util.find_els(BIND_HOLDER) {
            from(i, 4, "TransOffset", SUM, "Result");
            let placed: usize = util.input(4, util.find_in(i, 4, "TransOffset").unwrap()).unwrap().src as usize;
            from(placed, 4, "InputA", ROTATE, "Vector");
            from(placed, 4, "InputB", SUM, "Result");
            from(i, 4, "RotOffset", MAKE_VEC, "Vector3f");
            let angles: usize = util.input(4, util.find_in(i, 4, "RotOffset").unwrap()).unwrap().src as usize;
            from(angles, 2, "Y", DEGREES, "F32");
        }
        let old: Ainb = Ainb::parse(&sarc::get(&sarc::parse(&navi_raw).unwrap(), NAVI_UTILITY).unwrap().data).unwrap();
        for i in old.els.len()..util.els.len() {
            for x in util.input_ids(i, 0).into_iter().filter_map(|g| util.input(0, g)).filter(|x| x.src >= 0) {
                let is = |p: &Plug| -> bool { p.a == x.src as u32 && p.b == x.name };
                assert!(util.params[i].group(5).iter().any(is) && !util.params[i].group(0).iter().any(is), "node {i} reads {} as a number", util.s(x.name));
            }
            for x in [4, 5].into_iter().flat_map(|k| util.input_ids(i, k).into_iter().filter_map(|g| util.input(k, g)).collect::<Vec<Input>>()).filter(|x| x.src >= 0) {
                assert_eq!(util.params[x.src as usize].group(0).iter().filter(|p| p.a as usize == i).count(), 1, "node {i} is fed {}", util.s(x.name));
                assert!(util.params[i].group(0).iter().all(|p| p.a != x.src as u32));
            }
        }
        eprintln!("Navi graph: {} -> {} nodes, {util_len} bytes", old.els.len(), util.els.len());
    }

    #[test]
    fn feat_the_holder_keeps_twenty_seven_upright_strips_on_the_still_bone() {
        let y: Byml = Byml::parse(&holder_param_bytes().unwrap()).unwrap();
        let holds: &Node = y.root.get("ActorHoldSettings").unwrap();
        let want: [(&str, &str, usize); 9] = [
            ("HpLit4", "Ootrr_HpHeart4", 6),
            ("HpLit2", "Ootrr_HpHeart2", 3),
            ("HpLit", "Ootrr_HpHeart", 3),
            ("HpQ3", "Ootrr_HpHeartQ3", 1),
            ("HpQ2", "Ootrr_HpHeartQ2", 1),
            ("HpQ1", "Ootrr_HpHeartQ1", 1),
            ("HpDark4", "Ootrr_HpHeartDark4", 6),
            ("HpDark2", "Ootrr_HpHeartDark2", 3),
            ("HpDark", "Ootrr_HpHeartDark", 3),
        ];
        let mut total: usize = 0;
        for (key, class, n) in want {
            let x: &Node = holds.get(key).unwrap();
            assert_eq!(x.get("MaxActors"), Some(&Node::I32(n as i32)), "{key}");
            assert_eq!(x.get("Actor").and_then(Node::as_str), Some(format!("Work/Actor/{class}.engine__actor__ActorParam.gyml").as_str()));
            assert_eq!(x.get("IsAutoRecreate"), Some(&Node::Bool(true)));
            assert_eq!(x.get("ResidentTypeIfAlsoHolder"), Some(&Node::U32(KEPT_WITH_HOLDER)));
            let binds: &[Node] = x.get("ModelBindSettings").and_then(Node::as_arr).unwrap();
            assert_eq!(binds.len(), n, "{key}");
            for b in binds {
                assert_eq!(b.get("BoneName").and_then(Node::as_str), Some("Root"));
                assert_eq!(b.get("ModelBindType"), Some(&Node::I32(1)));
            }
            total += binds.len();
        }
        assert_eq!((total, HELD), (27, 27));
        assert!(matches!(holds, Node::Map(m) if m.len() == want.len()));
    }

    const HELD: usize = 27;

    type Wire = (i16, i16, Vec<u8>);
    type Wires = RC<BM<(usize, usize, &'static str), Wire>>;

    #[derive(Clone, Copy)]
    struct View {
        camera: [f32; 3],
        navi: [f32; 3],
        yaw: f32,
        held: f32,
        target: &'static str,
    }

    const AHEAD: View = View { camera: [0.0, 0.0, 1.0], navi: [0.0; 3], yaw: 0.0, held: 1.0, target: "Enemy_Stalfos" };

    fn spun(yaw: f32, [x, y, z]: [f32; 3]) -> [f32; 3] {
        let (sin, cos): (f32, f32) = yaw.sin_cos();
        [x * cos + z * sin, y, z * cos - x * sin]
    }

    fn level(a: &Ainb, i: usize) -> bool {
        a.slots(i)[0].iter().any(|p| p.name == "CalcOnXZPlane" && p.val == flag(true))
    }

    fn count_frames(a: &Ainb, i: usize) -> f32 {
        let props: [Vec<Port<'_>>; 3] = a.slots(i);
        let val: &[u8] = &props[0].iter().find(|p| p.name == "CountFrames").unwrap().val;
        f32::from_le_bytes([val[0], val[1], val[2], val[3]])
    }

    struct Bar<'a> {
        a: &'a Ainb,
        view: View,
        sides: RC<BM<usize, [f32; 3]>>,
        wires: &'a Wires,
        numbers: RC<BM<(usize, i16), i32>>,
        max: i32,
        now: i32,
        locked: bool,
        affiliation: i32,
        awake: BS<(String, i32)>,
        asleep: BS<(String, i32)>,
        binds: Vec<usize>,
    }

    impl Bar<'_> {
        fn wire(&self, i: usize, k: usize, name: &'static str) -> Wire {
            self.wires
                .borrow_mut()
                .entry((i, k, name))
                .or_insert_with(|| {
                    let x: Input = self.a.input(k, self.a.find_in(i, k, name).unwrap()).unwrap();
                    (x.src, x.plug, x.val)
                })
                .clone()
        }

        fn number(&self, i: usize, name: &'static str) -> i32 {
            let (src, plug, val): Wire = self.wire(i, 0, name);
            if src < 0 { i32::from_le_bytes([val[0], val[1], val[2], val[3]]) } else { self.value(src as usize, plug) }
        }

        fn value(&self, i: usize, out: i16) -> i32 {
            let known: Option<i32> = self.numbers.borrow().get(&(i, out)).copied();
            if let Some(v) = known {
                return v;
            }
            let v: i32 = match self.a.el_name(i) {
                _ if i == ENEMY_ATTN_NODE => {
                    let w: u32 = self.a.out_word(i, 0, out as usize).unwrap();
                    assert!(w & LINKED != 0 && self.a.s(w & !LINKED) == "Affiliation");
                    self.affiliation
                }
                LIFE_BY_ACTOR => [self.max, self.now][out as usize],
                PICK_S32 => self.number(i, if self.truth(i) { "TrueValue" } else { "FalseValue" }),
                ADD_S32 => self.number(i, "InputA") + self.number(i, "InputB"),
                SUB_S32 => self.number(i, "InputA") - self.number(i, "InputB"),
                n => panic!("{n} gives no number"),
            };
            self.numbers.borrow_mut().insert((i, out), v);
            v
        }

        fn truth(&self, i: usize) -> bool {
            let ask: usize = self.wire(i, 1, "Bool").0 as usize;
            match self.a.el_name(ask) {
                LESS_S32 => self.number(ask, "S32") < self.number(ask, "S32Base"),
                CHECK_NAME => {
                    assert_eq!(self.a.input(5, self.a.find_in(ask, 5, "Actor").unwrap()).unwrap().src as usize, ATTN_NODE);
                    self.a.in_str(ask, "ActorFileName").unwrap() == self.view.target
                }
                n => panic!("{n} gives no answer"),
            }
        }

        fn float(&self, i: usize, name: &str) -> f32 {
            let x: Input = self.a.input(2, self.a.find_in(i, 2, name).unwrap()).unwrap();
            if x.src < 0 {
                return f32::from_le_bytes([x.val[0], x.val[1], x.val[2], x.val[3]]);
            }
            let from: usize = x.src as usize;
            match self.a.el_name(from) {
                PICK_F32 => self.float(from, if self.truth(from) { "A" } else { "B" }),
                DEGREES => self.float(from, "F32").to_degrees(),
                ATAN2 => self.float(from, "InputB").atan2(self.float(from, "InputA")),
                ELEMENTS => self.vector(from, "Vector")[x.plug as usize],
                n => panic!("{n} gives no float"),
            }
        }

        fn side(&self, i: usize) -> [f32; 3] {
            let known: Option<[f32; 3]> = self.sides.borrow().get(&i).copied();
            if let Some(v) = known {
                return v;
            }
            let [x, high, z]: [f32; 3] = spun(-self.view.yaw, self.vector(i, "Input"));
            let y: f32 = if level(self.a, i) { 0.0 } else { high };
            let long: f32 = x.hypot(y).hypot(z);
            let v: [f32; 3] = [x / long, y / long, z / long];
            self.sides.borrow_mut().insert(i, v);
            v
        }

        fn vector(&self, i: usize, name: &str) -> [f32; 3] {
            let x: Input = self.a.input(4, self.a.find_in(i, 4, name).unwrap()).unwrap();
            if x.src < 0 {
                return [0, 4, 8].map(|k| f32::from_le_bytes([x.val[k], x.val[k + 1], x.val[k + 2], x.val[k + 3]]));
            }
            let from: usize = x.src as usize;
            match self.a.el_name(from) {
                MAKE_VEC => ["X", "Y", "Z"].map(|k| self.float(from, k)),
                SUM => {
                    let (p, q): ([f32; 3], [f32; 3]) = (self.vector(from, "InputA"), self.vector(from, "InputB"));
                    [0, 1, 2].map(|k| p[k] + q[k])
                }
                CAMERA => {
                    assert_eq!(x.plug, 1);
                    self.view.camera
                }
                SPLIT => self.view.navi,
                SUB_VEC => {
                    let (p, q): ([f32; 3], [f32; 3]) = (self.vector(from, "InputA"), self.vector(from, "InputB"));
                    [0, 1, 2].map(|k| p[k] - q[k])
                }
                TO_LOCAL => self.side(from),
                SCALE => {
                    let by: f32 = self.float(from, "F32");
                    self.vector(from, "Vector").map(|v| v * by)
                }
                ROTATE => {
                    let turn: usize = self.a.input(5, self.a.find_in(from, 5, "Mat33F").unwrap()).unwrap().src as usize;
                    let ([x, y, z], [lx, _, lz]): ([f32; 3], [f32; 3]) = (self.vector(from, "Vector"), self.vector(turn, "Vector"));
                    [x * lz + z * lx, y, z * lz - x * lx]
                }
                n => panic!("{n} gives no vector"),
            }
        }

        fn run(&mut self, i: usize) {
            let kids: Vec<(usize, String)> = self.a.params[i].group(2).iter().map(|p| (p.a as usize, self.a.s(p.b).to_string())).collect();
            let name: String = self.a.el_name(i).to_string();
            if name == LE_SEL {
                let way: &str = if self.number(i, "S32") <= self.number(i, "S32Base") { "if_true" } else { "if_false" };
                return self.run(kids.iter().find(|k| k.1 == way).unwrap().0);
            }
            if name == TIMER {
                let way: &str = if self.view.held * FRAME_RATE < count_frames(self.a, i) { "NotFinish" } else { "Finish" };
                return self.run(kids.iter().find(|k| k.1 == way).unwrap().0);
            }
            if self.a.el_type(i) == SWITCH {
                let (src, plug, _): Wire = self.wire(i, 1, "Input");
                assert_eq!(plug, 0);
                let on: bool = match src as usize {
                    LOCKON_BOOL => self.locked,
                    n if self.a.el_name(n) == EQUAL_S32 => {
                        let w: u32 = self.a.out_word(n, 1, plug as usize).unwrap();
                        assert!(w & LINKED != 0 && self.a.s(w & !LINKED) == "Bool");
                        self.number(n, "S32") == self.number(n, "S32Base")
                    }
                    n => panic!("node {n} is no gate"),
                };
                let way: &str = if on { "True" } else { "False" };
                return self.run(kids.iter().find(|k| k.1 == way).unwrap().0);
            }
            let slot = |a: &Ainb| -> (String, i32) { (a.in_str(i, "Key").unwrap().to_string(), a.in_s32(i, "Index").unwrap()) };
            match name.as_str() {
                WAKE => assert!(self.awake.insert(slot(self.a))),
                SLEEP if self.a.slots(i)[0].iter().any(|p| p.name == "IsForeachActor" && p.val == flag(true)) => {
                    let key: String = slot(self.a).0;
                    let held: i32 = STRIPS.iter().find(|s| s.key == key).unwrap().held();
                    self.asleep.extend((0..held).map(|k| (key.clone(), k)));
                }
                SLEEP => assert!(self.asleep.insert(slot(self.a))),
                BIND_HOLDER => self.binds.push(i),
                IDLE => {}
                _ => {
                    assert_eq!(self.a.el_type(i), PARALLEL);
                    kids.iter().for_each(|k| self.run(k.0));
                }
            }
        }
    }

    struct Heart {
        quarters: i32,
        at: [f32; 3],
        front: [f32; 3],
    }

    struct Graph {
        a: Ainb,
        wires: Wires,
        top: usize,
    }

    impl Graph {
        fn open() -> Option<Graph> {
            let Some(dir) = dump() else {
                eprintln!("skipped: set OOTRR_ROMFS");
                return None;
            };
            let mut rf: Romfs = Romfs::open(&dir).unwrap();
            let base: Vec<Entry> = sarc::parse(&rf.read_zs(NAVI_PACK).unwrap()).unwrap();
            let a: Ainb = Ainb::parse(&patch_navi_utility(&sarc::get(&base, NAVI_UTILITY).unwrap().data, None).unwrap()).unwrap();
            let top: usize = a.params[UPDATE_PAR].group(2).last().unwrap().a as usize;
            Some(Graph { a, wires: RC::new(BM::new()), top })
        }

        fn hearts(&self, target: (bool, i32), now: i32, max: i32) -> Vec<Heart> {
            let mut all: Vec<Heart> = self.seen(AHEAD, target, now, max);
            all.sort_by(|p, q| q.at[1].total_cmp(&p.at[1]).then(p.at[0].total_cmp(&q.at[0])));
            all
        }

        fn seen(&self, view: View, (locked, affiliation): (bool, i32), now: i32, max: i32) -> Vec<Heart> {
            let (awake, asleep): (BS<(String, i32)>, BS<(String, i32)>) = (BS::new(), BS::new());
            let mut b: Bar = Bar { a: &self.a, view, sides: RC::new(BM::new()), wires: &self.wires, numbers: RC::new(BM::new()), max, now, locked, affiliation, awake, asleep, binds: Vec::new() };
            b.run(self.top);
            assert!(b.awake.is_disjoint(&b.asleep), "{now}/{max}");
            assert_eq!(b.awake.len() + b.asleep.len(), HELD, "{now}/{max}: every strip is told what to do");
            let mut bound: BS<(String, i32)> = BS::new();
            let mut all: Vec<Heart> = Vec::new();
            for i in &b.binds {
                let (key, idx): (&str, i32) = (self.a.in_str(*i, "ActorHolderKey").unwrap(), self.a.in_s32(*i, "ActorHolderIndex").unwrap());
                assert!(bound.insert((key.to_string(), idx)));
                let s: &Strip = STRIPS.iter().find(|s| s.key == key).unwrap();
                let mid: [f32; 3] = b.vector(*i, "TransOffset");
                let [tilt, turn, roll]: [f32; 3] = b.vector(*i, "RotOffset");
                assert_eq!((tilt, roll), (0.0, 0.0));
                let q: i32 = if s.quarters > 0 { s.quarters } else if s.lit { HEART_HP } else { 0 };
                let front: [f32; 3] = spun(view.yaw + turn.to_radians(), [0.0, 0.0, 1.0]);
                all.extend((0..s.hearts).map(|k| {
                    let along: [f32; 3] = spun(turn.to_radians(), [line_x(k, s.hearts, HEART_STEP), 0.0, 0.0]);
                    Heart { quarters: q, at: spun(view.yaw, [0, 1, 2].map(|n| mid[n] + along[n])), front }
                }));
            }
            assert_eq!(bound, b.awake, "{now}/{max}: every woken strip is bound");
            all
        }

        fn shown(&self, now: i32, max: i32) -> [usize; 3] {
            let all: Vec<Heart> = self.hearts((true, 1), now, max);
            let full: usize = all.iter().filter(|h| h.quarters == HEART_HP).count();
            let part: usize = all.iter().find(|h| (1..HEART_HP).contains(&h.quarters)).map_or(0, |h| h.quarters as usize);
            let dark: usize = all.iter().filter(|h| h.quarters == 0).count();
            [full, part, dark]
        }
    }

    fn cells(hp: i32) -> i32 {
        if hp <= 0 { 0 } else { ((hp + HEART_HP - 1) / HEART_HP).min(ROWS * PER_ROW) }
    }

    fn near(p: f32, q: f32) -> bool {
        (p - q).abs() < 1e-5
    }

    #[test]
    fn bug_no_hearts_show_on_a_target_that_is_not_an_enemy() {
        let Some(g) = Graph::open() else { return };
        for (now, max) in [(1, 1), (9, 9), (30, 60), (100, 100), (120, 120), (0, 0)] {
            for aff in [-1, 0, 2, 3, 4, 5, 6, 0x82c7_c669u32 as i32] {
                assert!(g.hearts((true, aff), now, max).is_empty(), "locked aff={aff} {now}/{max}");
            }
            for aff in 0..=5 {
                assert!(g.hearts((false, aff), now, max).is_empty(), "unlocked aff={aff} {now}/{max}");
            }
        }
        assert_eq!(g.hearts((true, 1), 9, 9).len(), 3);
    }

    #[test]
    fn bug_no_hearts_show_on_a_business_scrub_but_other_scrubs_keep_theirs() {
        let Some(g) = Graph::open() else { return };
        for (target, hp, hearts) in [("Enemy_Scrub_Business", 100, 0), ("Enemy_Scrub_Mad", 1, 1), ("Enemy_Scrub_Deku", 100, 25), ("Enemy_Scrub_Deku_Brothers", 100, 25), ("Enemy_Stalfos", 12, 3)] {
            assert_eq!(g.seen(View { target, ..AHEAD }, (true, 1), hp, hp).len(), hearts, "{target} {hp}/{hp}");
        }
    }

    #[test]
    fn bug_the_hearts_stay_hidden_until_navi_settles_above_the_enemy() {
        let Some(g) = Graph::open() else { return };
        assert_eq!(audit(&g.a), Vec::<String>::new());
        let shown = |held: f32, aff: i32| -> usize { g.seen(View { held, ..AHEAD }, (true, aff), 9, 9).len() };
        for held in [0.0, 1.0 / 60.0, 0.1, 0.2, 0.3] {
            assert_eq!(shown(held, 1), 0, "{held} s after the lock-on");
        }
        for held in [20.0 / 60.0, 0.5, 60.0] {
            assert_eq!((shown(held, 1), shown(held, 2)), (3, 0), "{held} s after the lock-on");
        }
        let kids = |i: usize| -> Vec<(usize, &str)> { g.a.params[i].group(2).iter().map(|p| (p.a as usize, g.a.s(p.b))).collect() };
        let is_off = |i: usize, name: &str| -> bool { g.a.slots(i)[0].iter().any(|p| p.name == name && p.val == flag(false)) };
        let ours: Vec<usize> = g.a.find_els(TIMER);
        assert_eq!(ours.len(), 1);
        let timer: usize = ours[0];
        assert!((count_frames(&g.a, timer) / FRAME_RATE - 0.32).abs() < 1e-6);
        for name in ["IsLoop", "IsCountUpdateOnReset", "NoChangeWhenChildIsBusy", "SelectChildOnEnterOnly"] {
            assert!(is_off(timer, name), "{name}");
        }
        let enemy: usize = kids(g.top)[0].0;
        assert_eq!(kids(enemy)[0], (timer, "True"));
        for i in [g.top, enemy] {
            assert!(g.a.el_type(i) == SWITCH && is_off(i, "IsNoSelectWhenChildBusy"), "node {i} leaves the wait at once");
        }
        let readers: usize = (0..g.a.els.len()).flat_map(&kids).filter(|k| k.0 == timer).count();
        assert_eq!(readers, 1, "only the enemy branch reaches the wait");
        let ways: Vec<(usize, &str)> = kids(timer);
        assert_eq!(ways.iter().map(|k| k.1).collect::<Vec<&str>>(), ["NotFinish", "Finish"]);
        assert!(kids(ways[0].0).iter().any(|k| g.a.el_name(k.0) == IDLE), "the wait stays busy after the hearts are put to sleep");
    }

    #[test]
    fn feat_bright_and_quarter_hearts_show_exact_health_left_and_dark_hearts_the_rest() {
        let Some(g) = Graph::open() else { return };
        let want: [((i32, i32), [usize; 3]); 18] = [
            ((1, 1), [0, 1, 0]),
            ((2, 2), [0, 2, 0]),
            ((1, 2), [0, 1, 0]),
            ((9, 9), [2, 1, 0]),
            ((7, 9), [1, 3, 1]),
            ((6, 9), [1, 2, 1]),
            ((2, 9), [0, 2, 2]),
            ((0, 9), [0, 0, 3]),
            ((14, 14), [3, 2, 0]),
            ((3, 14), [0, 3, 3]),
            ((40, 40), [10, 0, 0]),
            ((8, 40), [2, 0, 8]),
            ((60, 60), [15, 0, 0]),
            ((42, 60), [10, 2, 4]),
            ((10, 60), [2, 2, 12]),
            ((100, 100), [25, 0, 0]),
            ((119, 120), [29, 3, 0]),
            ((100, 200), [25, 0, 5]),
        ];
        for ((now, max), hearts) in want {
            assert_eq!(g.shown(now, max), hearts, "{now}/{max}");
        }
        assert_eq!(g.shown(14, 10), [3, 2, 0]);
    }

    #[test]
    fn feat_the_hearts_fill_up_to_three_rows_of_ten_from_top_left_to_bottom_right() {
        const HEART_WIDE: f32 = 0.325 * HEART_SCALE;
        let Some(g) = Graph::open() else { return };
        assert!(HEART_STEP > HEART_WIDE && ROW_Y.windows(2).all(|w| w[0] - w[1] > HEART_WIDE), "hearts do not overlap");
        assert_eq!((ROW_Y, LINE_Z, HEART_SCALE), ([0.35, 0.235, 0.12], 0.2, 0.29));
        assert!(near(HEART_STEP, 0.114_791_67), "{HEART_STEP}");
        assert!(ROW_Y.iter().all(|y| *y > 0.0) && NOTE.contains("above Navi"));
        let cap: i32 = ROWS * PER_ROW * HEART_HP;
        for (now, max) in (1..=160).flat_map(|max| (0..=max).map(move |now| (now, max))).chain([(14, 10)]) {
            let all: Vec<Heart> = g.hearts((true, 1), now, max);
            let total: i32 = cells(max.max(now));
            assert_eq!(all.len() as i32, total, "{now}/{max}: one heart slot per 4 health, rounded up");
            let shown_hp: i32 = now.clamp(0, cap);
            for (k, h) in (0..total).zip(&all) {
                let (row, col): (i32, i32) = (k / PER_ROW, k % PER_ROW);
                let want_q: i32 = (shown_hp - k * HEART_HP).clamp(0, HEART_HP);
                assert_eq!(h.quarters, want_q, "{now}/{max} heart {k}: exact quarters");
                let want: [f32; 3] = [line_x(col, total.min(PER_ROW), HEART_STEP), ROW_Y[row as usize], LINE_Z];
                assert!((0..3).all(|x| near(h.at[x], want[x])), "{now}/{max} heart {k}: {:?}, not {want:?}", h.at);
            }
        }
    }

    #[test]
    fn bug_the_hearts_stand_on_the_line_from_navi_to_the_camera_at_any_pitch_and_face_it() {
        let Some(g) = Graph::open() else { return };
        let navi: [f32; 3] = [3.0, 1.5, -2.0];
        let sides: Vec<(f32, f32)> = (0..12).flat_map(|n| (0..12).map(move |k| (n as f32 * 30.0, k as f32 * 30.0))).collect();
        for (now, max) in [(14, 14), (3, 14), (42, 60), (100, 200)] {
            let plain: Vec<Heart> = g.seen(AHEAD, (true, 1), now, max);
            for ((yaw, side), pitch) in sides.iter().flat_map(|v| [-60.0f32, -25.0, 0.0, 25.0, 60.0].map(|p| (*v, p))) {
                let (sin, cos): (f32, f32) = side.to_radians().sin_cos();
                let (rise, flat): (f32, f32) = pitch.to_radians().sin_cos();
                let line: [f32; 3] = [flat * sin, rise, flat * cos];
                let view: View = View { camera: [0, 1, 2].map(|n| navi[n] + 4.0 * line[n]), navi, yaw: yaw.to_radians(), ..AHEAD };
                let shown: Vec<Heart> = g.seen(view, (true, 1), now, max);
                assert_eq!(shown.len(), plain.len());
                for (h, p) in shown.iter().zip(&plain) {
                    let ok = |got: f32, want: f32| -> bool { (got - want).abs() < 1e-4 };
                    let want: [f32; 3] = [line[0] * LINE_Z + p.at[0] * cos, line[1] * LINE_Z + p.at[1], line[2] * LINE_Z - p.at[0] * sin];
                    assert_eq!(h.quarters, p.quarters);
                    assert!((0..3).all(|n| ok(h.at[n], want[n])), "Navi {yaw}, camera {side}, pitch {pitch}: {:?}, not {want:?}", h.at);
                    assert!(ok(h.front[0], sin) && ok(h.front[1], 0.0) && ok(h.front[2], cos), "Navi {yaw}, camera {side}, pitch {pitch}: faces {:?}", h.front);
                }
            }
        }
    }

    #[test]
    fn feat_every_strip_is_its_own_actor_in_its_own_model() {
        let Some(dir) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&dir).unwrap();
        let rst: Rst = crate::rsizetable::load(&mut rf).unwrap();
        let none = |_: &str| -> Option<Vec<u8>> { None };
        let old: Tables = Tables::load(&mut rf, &none).unwrap();
        let m: pack::Made = stage(&mut rf, &none, &rst, Mode::On).unwrap();
        let heart: Vec<u8> = rf.read_zs(&look::source()).unwrap();
        let keys: BM<String, u64> = bfres::keys(&rf.read_zs(NAMES).unwrap()).unwrap();
        let was: &Node = rows::need(&old.info, HEART_BASE, rows::ACTOR_INFO).unwrap();
        let mut file = |p: &str| -> Vec<u8> { rf.zs.decompress(&m.outs.iter().find(|o| o.path == p).unwrap().z).unwrap() };
        let info: Byml = Byml::parse(&file(rows::ACTOR_INFO)).unwrap();
        let game: Byml = Byml::parse(&file(rows::GAME_ACTOR_INFO)).unwrap();
        let tag: Table = Table::parse(&file(TAG)).unwrap();
        assert_eq!(STRIPS[8].model().as_str(), dark::MODEL);
        for s in &STRIPS {
            let (class, model, fmdb): (&str, String, &str) = (s.class, s.model(), s.fmdb);
            let row: &Node = rows::need(&info, class, rows::ACTOR_INFO).unwrap();
            let parts: i64 = if s.quarters > 0 { 2 } else { i64::from(s.hearts) };
            assert_eq!(int(row, RENDER_HEAP), int(was, RENDER_HEAP) * parts, "{class}");
            if s.fmdb != dark::FMDB {
                let l: look::Line = look::build_strip(&heart, &keys, s).unwrap();
                assert_eq!((row.get("ModelAabbMin"), row.get("ModelAabbMax")), (Some(&put3(l.min)), Some(&put3(l.max))), "{class}");
                let path: String = model_file(look::PROJECT, fmdb);
                assert_eq!(file(&path), l.bytes, "{path}");
                let size: u32 = m.sizes.iter().find(|x| x.0 == path).unwrap().1;
                assert!(size as usize >= l.bytes.len() + 0x10000 && size > rst.get(&look::source()).unwrap(), "{path}");
            } else {
                assert_eq!((row.get("ModelAabbMin"), row.get("ModelAabbMax")), (was.get("ModelAabbMin"), was.get("ModelAabbMax")), "{class}");
                assert_eq!(file(&dark::file()), dark::model(&heart, &keys).unwrap());
            }
            assert_eq!(row.get("FmdbName").and_then(Node::as_str), Some(fmdb));
            assert_eq!(row.get("ModelProjectName").and_then(Node::as_str), Some(look::PROJECT));
            assert!(rows::need(&game, class, rows::GAME_ACTOR_INFO).is_ok());
            assert_eq!(tag.tags_of(class), old.tag.tags_of(HEART_BASE));
            let es: Vec<Entry> = sarc::parse(&file(&pack_of(class))).unwrap();
            let y: Byml = Byml::parse(&sarc::get(&es, &actor_file(class)).unwrap().data).unwrap();
            let comps: &Node = y.root.get("Components").unwrap();
            assert_eq!(comps.get("ModelInfoRef").and_then(Node::as_str), Some(format!("?{model}").as_str()));
            assert!(STRIP_COMPS.iter().all(|c| comps.get(c).is_none()));
            let mi: Byml = Byml::parse(&sarc::get(&es, &model).unwrap().data).unwrap();
            assert_eq!(mi.root.get("FmdbName").and_then(Node::as_str), Some(fmdb));
            for p in [actor_file(class), pack_of(class), s.model(), model_file(look::PROJECT, fmdb)] {
                assert!(m.sizes.iter().any(|x| x.0 == p), "{p}");
            }
        }
        let req: BS<String> = crate::required::list(&crate::slice::data::Data::load().unwrap()).into_iter().collect();
        for p in dark::sources().into_iter().chain([NAVI_PACK.to_string(), pack_of(HEART_BASE), NAMES.to_string()]) {
            assert!(req.contains(&p), "{p} is in required::list");
        }
        for p in dark::sources().iter().chain([&pack_of(HEART_BASE)]) {
            assert!(m.outs.iter().all(|o| o.path != *p), "{p} stays the game's own");
        }
        assert_eq!(rows::own_heap(&info, NAVI).unwrap(), rows::own_heap(&old.info, NAVI).unwrap() + NAVI_HEAP_EXTRA);
        assert_eq!(rows::need(&info, HEART_BASE, rows::ACTOR_INFO).unwrap(), rows::need(&old.info, HEART_BASE, rows::ACTOR_INFO).unwrap());
    }

    #[test]
    fn feat_the_item_mode_graph_asks_for_the_flag_before_the_lock_on_selector() {
        let Some(dir) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&dir).unwrap();
        let base: Vec<Entry> = sarc::parse(&rf.read_zs(NAVI_PACK).unwrap()).unwrap();
        let raw: &[u8] = &sarc::get(&base, NAVI_UTILITY).unwrap().data;
        let out: Vec<u8> = patch_navi_utility(raw, Some(item::FLAG)).unwrap();
        let a: Ainb = Ainb::parse(&out).unwrap();
        assert_eq!(audit(&a), Vec::<String>::new());
        assert_eq!(a.write().unwrap(), out);
        let on: Ainb = Ainb::parse(&patch_navi_utility(raw, None).unwrap()).unwrap();
        let asks: Vec<usize> = a.find_els(GET).into_iter().filter(|i| a.in_str(*i, "GameDataFullName") == Some(item::FLAG)).collect();
        assert_eq!(asks.len(), 1);
        assert_eq!(a.els.len(), on.els.len() + STRIPS.len() + 3);
        assert_eq!(a.find_els(SLEEP).len(), on.find_els(SLEEP).len() + STRIPS.len());
        let kids = |g: &Ainb, i: usize| -> Vec<usize> { g.params[i].group(2).iter().map(|p| p.a as usize).collect() };
        let gate: usize = *kids(&a, UPDATE_PAR).last().unwrap();
        let lockon: usize = *kids(&on, UPDATE_PAR).last().unwrap();
        assert_eq!(a.el_type(gate), on.el_type(lockon));
        let (branches, was): (Vec<usize>, Vec<usize>) = (kids(&a, gate), kids(&on, lockon));
        assert_eq!(branches.len(), 2);
        assert_eq!(branches[0], lockon, "found: the lock-on selector");
        assert_eq!(kids(&a, lockon), was, "the lock-on selector is the always-on one");
        assert!(!was.contains(&branches[1]), "not found: its own sleep node");
        assert_eq!(kids(&a, branches[1]).iter().filter(|i| a.el_name(**i) == SLEEP).count(), STRIPS.len());
    }

    fn with(mode: &str) -> St {
        let mut s: St = St::default();
        s.set(SETTING, Value::s(mode)).unwrap();
        s
    }

    #[test]
    fn feat_the_default_string_is_unchanged_and_every_mode_round_trips() {
        assert_eq!(St::default().encode().unwrap(), "OOTRR1-EYAQCJYBAEZQCAKOAEBGSAIAQ4AQCAH2AEAQB35B");
        assert_eq!(with("off").encode().unwrap(), St::default().encode().unwrap());
        for (id, mode) in [("off", Mode::Off), ("junk", Mode::Junk), ("key", Mode::Key), ("on", Mode::On)] {
            let back: St = St::decode(&with(id).encode().unwrap()).unwrap().settings;
            assert_eq!(back.text(SETTING).unwrap(), id);
            let mut bad: Vec<String> = Vec::new();
            assert_eq!(read(&back, &mut bad), mode);
            assert!(bad.is_empty());
            assert_eq!(crate::slice::support::plan(&back).unwrap().qol.enemy_health_bars, mode);
        }
    }

    #[test]
    fn feat_the_menu_lists_four_choices_in_order_and_keeps_their_wire_codes() {
        let s: Setting = setting();
        let rows: Vec<(&str, &str, Option<usize>)> = s.choices.iter().map(|c| (c.id.as_str(), c.label.as_str(), c.wire)).collect();
        assert_eq!(rows, [("off", "None", Some(0)), ("junk", "Junk Item", Some(2)), ("key", "Key Item", Some(3)), ("on", "Start With", Some(1))]);
        assert_eq!(s.default, Value::s("off"));
        let on = |f: fn(Mode) -> bool| -> Vec<Mode> { [Mode::Off, Mode::Junk, Mode::Key, Mode::On].into_iter().filter(|m| f(*m)).collect() };
        assert_eq!(on(Mode::on), [Mode::Junk, Mode::Key, Mode::On]);
        assert_eq!(on(Mode::shuffled), [Mode::Junk, Mode::Key]);
        assert_eq!(on(Mode::key), [Mode::Key]);
        assert_eq!(on(|m| m.gate() == Some(item::FLAG)), [Mode::Junk, Mode::Key]);
    }

    #[test]
    fn feat_start_with_reads_a_string_written_by_the_old_toggle() {
        let new: &Schema = crate::settings::schema();
        let mut old: Schema = new.clone();
        let at: usize = old.settings.iter().position(|s| s.id == SETTING).unwrap();
        old.settings[at] = Setting::toggle(NUM, SETTING, "world", "Enemy Health Bars", false).tip(NOTE);
        let mut v: Vals = old.defaults();
        v.insert(SETTING.to_string(), Value::Bool(true));
        let t: String = old.encode(&v).unwrap();
        assert_eq!(t, with("on").encode().unwrap());
        assert_eq!(St::decode(&t).unwrap().settings.text(SETTING).unwrap(), "on");
    }

    #[test]
    fn feat_the_number_is_unique_and_the_setting_stays_with_link_and_navi() {
        let schema: &Schema = crate::settings::schema();
        assert_eq!(NUM, 772);
        assert_eq!(schema.get(SETTING).unwrap().num, NUM);
        assert_eq!(schema.settings.iter().filter(|s| s.num == NUM).count(), 1);
        assert!(crate::settings::list::retired_num(NUM).is_none() && !crate::settings::list::retired_id(SETTING));
        assert_eq!(crate::settings::menu::control(SETTING).map(|c| c.page.id), Some("tweaks"));
    }
}
