use std::collections::BTreeMap as BM;
use std::path::{Path as P, PathBuf as PB};

use crate::bfres;
use crate::bombchu_bag::actor::{int, put3, same_int, RENDER_HEAP};
use crate::byml::{Byml, Node};
use crate::custom_enemies::beamos::rename_bfres_str;
use crate::custom_enemies::pack::Made;
use crate::enemy_health_bars::item::{HEART_MODEL, ITEM, PICKUP};
use crate::enemy_health_bars::{dark, Strip, BONE, HEART_BASE, HEART_SCALE, HEART_STEP};
use crate::error::{Error as E, Res};
use crate::fres::bin::{align, ptr_at, put, put16, put32, put64, u16_at, u32_at};
use crate::fres::dict::{self, Node as Leaf};
use crate::fres::half;
use crate::fres::merge::{again, check, merge, shift, Merged, Place};
use crate::fres::model::{self, Attr, Model, Vtx};
use crate::fres::rlt::{self, Section};
use crate::fres::space::ID;
use crate::key_colors::look::model_file;
use crate::pickup_pack::actor::MODEL_REF;
use crate::pickup_pack::closure::{actor_file, local, COMPONENTS};
use crate::pickup_pack::pack_of;
use crate::pickup_pack::rows::{self, ACTOR_INFO, HEAP, HEAP_MARGIN};
use crate::pickup_pack::sizes::{file_size, pack_size};
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst};
use crate::sarc::{self, Entry};
use crate::slice::silver_box;
use crate::staging::Out;
use crate::zs;

pub const PROJECT: &str = "Obj_Heart";
pub const FMDB: &str = "Obj_Ootrr_HpBar";
pub(super) const LIT1_FMDB: &str = "Obj_Ootrr_HpLit1";
pub const MODEL: &str = "Component/ModelInfo/Obj_Ootrr_HpBar.engine__component__ModelInfo.bgyml";
pub const HEARTS: usize = 5;
pub const FULL: usize = 4;
pub const SCALE: f64 = 0.2;
pub const STEP: f64 = 0.0725;
pub(super) const LIT_EMISSION: f32 = 2.2;
pub(super) const LIT_GUMMY: f32 = 2970.0;
const LIT_FROM: [f32; 4] = [0.0, -0.03, -10.0, 0.0];
const GLOW_FROM: &str = "ns_param_vector0";
const EMISSION: &str = "ns_emission_intensity";
const TRANSMISSION: &str = "ns_transmission_rate";
const GUMMY_GLOW: &str = "ns_param_scalar3";
const SEAM_INSET: f64 = 0.96;
const ROOM: u64 = 0x10000;
const FILE_CHARS: usize = 0x10;
const FILE_NAME: usize = 0x20;
const MODEL_DICT: usize = 0x30;
const MODEL_NAME: usize = 8;
const FIRST_LEAF: usize = 24;
const FIRST_SECTION_SIZE: usize = 28;

#[derive(Debug, Clone)]
pub struct Line {
    pub bytes: Vec<u8>,
    pub min: [f64; 3],
    pub max: [f64; 3],
}

pub fn bad(what: &str) -> E {
    E::Msg(format!("{ITEM}: {what}"))
}

pub fn source() -> String {
    model_file(PROJECT, PROJECT)
}

pub fn file() -> String {
    model_file(PROJECT, FMDB)
}

pub fn spot(i: usize, middle: [f64; 3]) -> Place {
    let x: f64 = (i as f64 - (HEARTS - 1) as f64 / 2.0) * STEP;
    Place { scale: [SCALE; 3], at: [x - middle[0] * SCALE, middle[1] * (1.0 - SCALE), middle[2] * (1.0 - SCALE)] }
}

fn text(b: &mut [u8], at: usize, s: &str) -> Res<usize> {
    put16(b, at, s.len() as u16)?;
    put(b, at + 2, s.as_bytes())?;
    Ok(at + 2 + s.len() + 1)
}

pub fn rename(b: &mut [u8], fmdb: &str) -> Res<()> {
    let m: Model = model::read(b)?;
    let secs: Vec<Section> = rlt::read(b)?;
    let [cpu, gpu, ..]: &[Section] = secs.as_slice() else { return Err(bad("the heart model has no buffer section")) };
    let tree: usize = ptr_at(b, MODEL_DICT)?;
    if u32_at(b, tree + 4)? != 1 {
        return Err(bad("the heart file does not hold one model, the game files differ"));
    }
    let full: String = format!("{PROJECT}.{fmdb}");
    let own: usize = align(cpu.pos + cpu.size, 8);
    let whole: usize = align(own + 2 + fmdb.len() + 1, 8);
    let end: usize = whole + 2 + full.len() + 1;
    if end > gpu.pos || b.get(own..end).is_none_or(|s| s.iter().any(|x| *x != 0)) {
        return Err(bad("the model has no room for its own name"));
    }
    text(b, own, fmdb)?;
    text(b, whole, &full)?;
    let leaves: Vec<Leaf> = dict::build(&[fmdb]);
    let leaf: &Leaf = leaves.get(1).ok_or_else(|| bad("the model name tree is empty"))?;
    put32(b, tree + FIRST_LEAF, leaf.bit)?;
    put16(b, tree + FIRST_LEAF + 4, leaf.left)?;
    put16(b, tree + FIRST_LEAF + 6, leaf.right)?;
    put64(b, tree + FIRST_LEAF + 8, own as u64)?;
    put64(b, m.fmdl + MODEL_NAME, own as u64)?;
    put64(b, FILE_NAME, whole as u64)?;
    put32(b, FILE_CHARS, (whole + 2) as u32)?;
    let table: usize = rlt::offset(b)?;
    put32(b, table + FIRST_SECTION_SIZE, (end - cpu.pos) as u32)
}

pub(super) fn paint_strip(b: &mut [u8], keys: &BM<String, u64>, lit: bool) -> Res<()> {
    let ms: Vec<bfres::Mat> = bfres::mats(b)?;
    let key = |name: &str| -> Res<u64> { keys.get(name).copied().ok_or_else(|| bad(&format!("the shader name table lacks {name}"))) };
    let set = |b: &mut [u8], name: &str, v: f32| -> Res<()> {
        let at: usize = bfres::scalar(&ms, dark::MATERIAL.0, key(name)?).ok_or_else(|| bad(&format!("the heart material lacks {name}")))?.at;
        bfres::write1(b, at, v)
    };
    if lit {
        let at: usize = bfres::find(&ms, dark::MATERIAL.0, key(GLOW_FROM)?).ok_or_else(|| bad(&format!("the heart material lacks {GLOW_FROM}")))?.at;
        bfres::write4(b, at, LIT_FROM)?;
    }
    set(b, TRANSMISSION, 0.0)?;
    set(b, EMISSION, if lit { LIT_EMISSION } else { 0.0 })?;
    set(b, GUMMY_GLOW, if lit { LIT_GUMMY } else { 0.0 })
}

fn read_pts(b: &[u8], gpu: usize, v: &Vtx) -> Res<(usize, Vec<[f64; 3]>)> {
    let p: Attr = Model::attr(v, "_p0").filter(|a| a.format == 0x1505).ok_or_else(|| bad("the heart buffer has no half-float position"))?;
    let mut pts: Vec<[f64; 3]> = Vec::with_capacity(v.count);
    for i in 0..v.count {
        let q: usize = gpu + v.offset + v.stride * i + p.offset;
        let xyz: [f64; 3] = [f64::from(half::to_f32(u16_at(b, q)?)), f64::from(half::to_f32(u16_at(b, q + 2)?)), f64::from(half::to_f32(u16_at(b, q + 4)?))];
        pts.push(xyz);
    }
    Ok((p.offset, pts))
}

fn clamp_half(b: &mut [u8], gpu: usize, v: &Vtx, poff: usize, pts: &[[f64; 3]], mid_y: f64, left: bool, below_mid: bool) -> Res<()> {
    let lim: f64 = if below_mid { 0.002 } else { -0.002 };
    for (i, pt) in pts.iter().enumerate() {
        let on_side: bool = if left { pt[0] < lim } else { pt[0] > -lim };
        let on_y: bool = if below_mid { pt[1] < mid_y } else { pt[1] > mid_y };
        if on_side && on_y {
            let q: usize = gpu + v.offset + v.stride * i + poff;
            put16(b, q, half::from_f32((pt[0] * SEAM_INSET) as f32))?;
            put16(b, q + 2, half::from_f32(mid_y as f32))?;
        }
    }
    Ok(())
}

pub(super) fn build_quarter(heart: &[u8], keys: &BM<String, u64>, s: &Strip) -> Res<Line> {
    if !(1..=3).contains(&s.quarters) {
        return Err(bad("a partial heart must hold 1, 2 or 3 quarters"));
    }
    let mut lit: Vec<u8> = heart.to_vec();
    paint_strip(&mut lit, keys, true)?;
    let (min, max): ([f64; 3], [f64; 3]) = shift(&mut lit, &ID, BONE)?;
    let mut dark_src: Vec<u8> = heart.to_vec();
    paint_strip(&mut dark_src, keys, false)?;
    let dim: Vec<u8> = dark::part(&dark_src)?;
    let mut b: Vec<u8> = merge(&lit, &dim, Place { scale: [1.0; 3], at: [0.0; 3] }, BONE)?.bytes;
    let m: Model = model::read(&b)?;
    let [v_lit, v_dim]: &[Vtx] = m.vtx.as_slice() else { return Err(bad("the partial heart lacks two vertex buffers")) };
    if m.shapes.len() != 2 || v_lit.count != v_dim.count || m.shapes[0].meshes.len() != m.shapes[1].meshes.len() {
        return Err(bad("the partial heart shapes do not match"));
    }
    let (poff, pts): (usize, Vec<[f64; 3]>) = read_pts(&b, m.gpu, v_lit)?;
    let lo_y: f64 = pts.iter().map(|p| p[1]).fold(f64::MAX, f64::min);
    let hi_y: f64 = pts.iter().map(|p| p[1]).fold(f64::MIN, f64::max);
    let mid_y: f64 = (lo_y + hi_y) * 0.5;
    if s.quarters == 1 {
        clamp_half(&mut b, m.gpu, v_lit, poff, &pts, mid_y, true, true)?;
        clamp_half(&mut b, m.gpu, v_dim, poff, &pts, mid_y, true, false)?;
    } else if s.quarters == 3 {
        clamp_half(&mut b, m.gpu, v_lit, poff, &pts, mid_y, false, false)?;
        clamp_half(&mut b, m.gpu, v_dim, poff, &pts, mid_y, false, true)?;
    }
    for k in 0..m.shapes[0].meshes.len() {
        let (ml, md): (&model::Mesh, &model::Mesh) = (&m.shapes[0].meshes[k], &m.shapes[1].meshes[k]);
        if ml.format != 1 || md.format != 1 || ml.count != md.count || ml.first != md.first {
            return Err(bad("the partial heart index buffers do not match"));
        }
        for t in 0..ml.count / 3 {
            let i0: usize = u16_at(&b, m.gpu + ml.offset + 2 * (3 * t))? as usize + ml.first;
            let i1: usize = u16_at(&b, m.gpu + ml.offset + 2 * (3 * t + 1))? as usize + ml.first;
            let i2: usize = u16_at(&b, m.gpu + ml.offset + 2 * (3 * t + 2))? as usize + ml.first;
            let tri: [usize; 3] = [i0, i1, i2];
            if tri.iter().any(|&v| v >= pts.len()) {
                return Err(bad("a partial heart index leaves its vertex buffer"));
            }
            let cx: f64 = (pts[tri[0]][0] + pts[tri[1]][0] + pts[tri[2]][0]) / 3.0;
            let low: f64 = mid_y - 0.001;
            let (keep_lit, keep_dim): (bool, bool) = match s.quarters {
                1 => (cx < 0.0 && tri.iter().any(|&v| pts[v][1] >= mid_y), cx >= 0.0 || tri.iter().any(|&v| pts[v][1] < low)),
                2 => (cx < 0.0, cx >= 0.0),
                _ => (cx < 0.0 || tri.iter().any(|&v| pts[v][1] < low), cx >= 0.0 && tri.iter().any(|&v| pts[v][1] >= mid_y)),
            };
            if !keep_lit {
                for c in 0..3 {
                    put16(&mut b, m.gpu + ml.offset + 2 * (3 * t + c), 0)?;
                }
            }
            if !keep_dim {
                for c in 0..3 {
                    put16(&mut b, m.gpu + md.offset + 2 * (3 * t + c), 0)?;
                }
            }
        }
    }
    rename(&mut b, s.fmdb)?;
    check(&b)?;
    Ok(Line { bytes: b, min, max })
}

pub fn strip_spot(k: usize, n: usize) -> Place {
    let step: f64 = f64::from(HEART_STEP) / f64::from(HEART_SCALE);
    Place { scale: [1.0; 3], at: [(k as f64 - (n - 1) as f64 * 0.5) * step, 0.0, 0.0] }
}

pub fn build_strip(heart: &[u8], keys: &BM<String, u64>, s: &Strip) -> Res<Line> {
    if s.quarters > 0 {
        return build_quarter(heart, keys, s);
    }
    let n: usize = s.hearts as usize;
    let mut one: Vec<u8> = heart.to_vec();
    if !s.lit {
        for (old, new) in dark::TEXTURES {
            rename_bfres_str(&mut one, old, new)?;
        }
    }
    paint_strip(&mut one, keys, s.lit)?;
    let mut b: Vec<u8> = one.clone();
    let (mut min, mut max): ([f64; 3], [f64; 3]) = shift(&mut b, &strip_spot(0, n).mat(), BONE)?;
    for k in 1..n {
        let m: Merged = again(&b, &one, &strip_spot(k, n).mat(), BONE, &format!("_{k}"))?;
        for x in 0..3 {
            min[x] = min[x].min(m.min[x]);
            max[x] = max[x].max(m.max[x]);
        }
        b = m.bytes;
    }
    rename(&mut b, s.fmdb)?;
    check(&b)?;
    Ok(Line { bytes: b, min, max })
}

pub fn strip_row(base: &Node, s: &Strip, l: &Line) -> Res<Vec<(&'static str, Node)>> {
    if base.get("ModelProjectName").and_then(Node::as_str) != Some(PROJECT) || base.get(RENDER_HEAP).is_none() {
        return Err(bad("the heart's actor row differs from the game files"));
    }
    let parts: i64 = if s.quarters > 0 { 2 } else { i64::from(s.hearts) };
    Ok(vec![
        ("FmdbName", Node::Str(s.fmdb.to_string())),
        ("ModelAabbMin", put3(l.min)),
        ("ModelAabbMax", put3(l.max)),
        (RENDER_HEAP, same_int(base.get(RENDER_HEAP), int(base, RENDER_HEAP) * parts)),
    ])
}

pub fn stage_strip(rf: &mut Romfs, rst: &Rst, m: &mut Made, keys: &BM<String, u64>, s: &Strip) -> Res<Line> {
    let z: Vec<u8> = rf.read(&source())?;
    let heart: Vec<u8> = rf.zs.decompress(&z)?;
    let l: Line = build_strip(&heart, keys, s)?;
    let path: String = model_file(PROJECT, s.fmdb);
    let parts: usize = if s.quarters > 0 { 2 } else { s.hearts as usize };
    m.sizes.push((path.clone(), size(rst, heart.len(), l.bytes.len(), parts)?));
    m.outs.push(Out { path, z: zs::compress_raw(&l.bytes, zs::dict_of(&z))?, old: 0, new: l.bytes.len() });
    Ok(l)
}

pub fn build(heart: &[u8]) -> Res<Line> {
    let (lo, hi): ([f64; 3], [f64; 3]) = shift(&mut heart.to_vec(), &ID, BONE)?;
    let middle: [f64; 3] = [0, 1, 2].map(|k| (lo[k] + hi[k]) / 2.0);
    let mut b: Vec<u8> = heart.to_vec();
    let (mut min, mut max): ([f64; 3], [f64; 3]) = shift(&mut b, &spot(0, middle).mat(), BONE)?;
    let dim: Vec<u8> = dark::part(heart)?;
    for i in 1..HEARTS {
        let p: Place = spot(i, middle);
        let m: Merged = if i < FULL { again(&b, heart, &p.mat(), BONE, &format!("_{i}"))? } else { merge(&b, &dim, p, BONE)? };
        for k in 0..3 {
            min[k] = min[k].min(m.min[k]);
            max[k] = max[k].max(m.max[k]);
        }
        b = m.bytes;
    }
    rename(&mut b, FMDB)?;
    check(&b)?;
    Ok(Line { bytes: b, min, max })
}

pub fn info(heart: &[u8], fmdb: &str) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(heart)?;
    for (k, want) in [("FmdbName", PROJECT), ("ModelProjectName", PROJECT)] {
        if y.root.get(k).and_then(Node::as_str) != Some(want) {
            return Err(bad(&format!("the {k} of the heart is not {want}, the game files differ")));
        }
    }
    y.root.set("FmdbName", Node::Str(fmdb.to_string()));
    y.write()
}

pub fn row(r: &mut Node, l: &Line) -> Res<()> {
    if r.get("ModelProjectName").and_then(Node::as_str) != Some(PROJECT) {
        return Err(bad("an actor row does not show the heart"));
    }
    r.set("FmdbName", Node::Str(FMDB.to_string()));
    r.set("ModelAabbMin", put3(l.min));
    r.set("ModelAabbMax", put3(l.max));
    for k in [HEAP, RENDER_HEAP] {
        if r.get(k).is_none() {
            return Err(bad(&format!("an actor row has no {k}")));
        }
    }
    r.set(RENDER_HEAP, same_int(r.get(RENDER_HEAP), int(r, RENDER_HEAP) * HEARTS as i64));
    r.set(HEAP, same_int(r.get(HEAP), int(r, HEAP) + 2 * i64::from(HEAP_MARGIN)));
    Ok(())
}

pub fn table_row(raw: &[u8], name: &str, l: &Line) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let list: &mut Vec<Node> = y.root.as_arr_mut().ok_or_else(|| bad("the actor table is not a list"))?;
    let r: &mut Node = list.iter_mut().find(|x| rows::id(x) == Some(name)).ok_or_else(|| bad(&format!("{name} has no actor row")))?;
    row(r, l)?;
    y.write()
}

fn size(rst: &Rst, old: usize, new: usize, n: usize) -> Res<u32> {
    let game: u64 = rst.get(&source()).map(u64::from).ok_or_else(|| bad("the heart model has no size table entry"))?;
    let work: u64 = game.saturating_sub(rsizetable::align(old as u64));
    u32::try_from(rsizetable::align(new as u64) + work * n as u64 + ROOM).map_err(|_| bad("the model is too large"))
}

pub fn stage_model(rf: &mut Romfs, base: &P, rst: &mut Rst) -> Res<Line> {
    let z: Vec<u8> = rf.read(&source())?;
    let heart: Vec<u8> = rf.zs.decompress(&z)?;
    let l: Line = build(&heart)?;
    rst.set_size(&file(), size(rst, heart.len(), l.bytes.len(), HEARTS)?)?;
    silver_box::write(base, &file(), &l.bytes, zs::dict_of(&z))?;
    Ok(l)
}

pub fn wear(mut es: Vec<Entry>, name: &str, model: &str, fmdb: &str) -> Res<Vec<Entry>> {
    let path: String = actor_file(name);
    let mut y: Byml = Byml::parse(&sarc::get(&es, &path).ok_or_else(|| bad(&format!("{name} has no actor parameter file")))?.data)?;
    let c: &mut Node = y.root.get_mut(COMPONENTS).ok_or_else(|| bad(&format!("{name} has no components")))?;
    if c.get(MODEL_REF).and_then(Node::as_str) != Some(local(HEART_MODEL).as_str()) {
        return Err(bad(&format!("{name} does not wear the {HEART_BASE} model")));
    }
    c.set(MODEL_REF, Node::Str(local(model)));
    let own: Vec<u8> = info(&sarc::get(&es, HEART_MODEL).ok_or_else(|| bad(&format!("{name} lacks the heart's model info")))?.data, fmdb)?;
    es.retain(|e| e.name != HEART_MODEL);
    sarc::set(&mut es, model, own);
    sarc::set(&mut es, &path, y.write()?);
    Ok(es)
}

pub fn is_pickup(name: &str) -> bool {
    crate::pickup_pack::kit::parent_of(name).unwrap_or(name) == PICKUP
}

pub fn dress(rf: &mut Romfs, base: &P, names: &[String]) -> Res<Vec<String>> {
    let todo: Vec<String> = names.iter().filter(|n| is_pickup(n)).cloned().collect();
    if todo.is_empty() {
        return Ok(todo);
    }
    let (mut rst, mut tables, dicts): (Rst, [Vec<u8>; 3], [Option<u32>; 3]) = silver_box::open_state(rf, base)?;
    let l: Line = stage_model(rf, base, &mut rst)?;
    let peers: Vec<(String, usize)> = sarc::parse(&rf.read_zs(&pack_of(HEART_BASE))?)?.into_iter().map(|e| (e.name, e.data.len())).collect();
    for n in &todo {
        let at: PB = base.join(pack_of(n));
        let z: Vec<u8> = std::fs::read(&at)?;
        let es: Vec<Entry> = wear(sarc::parse(&rf.zs.decompress(&z)?)?, n, MODEL, FMDB)?;
        let raw: Vec<u8> = sarc::write(&es)?;
        let len: usize = sarc::get(&es, MODEL).map(|e| e.data.len()).ok_or_else(|| bad(&format!("{n} lost its model info")))?;
        rst.set_size(MODEL, file_size(&rst, &peers, MODEL, len)?)?;
        rst.set_size(&pack_of(n), pack_size(raw.len())?)?;
        silver_box::write(base, &pack_of(n), &raw, zs::dict_of(&z))?;
        tables[0] = table_row(&tables[0], n, &l)?;
    }
    silver_box::save_state(base, &rst, &tables, &dicts)?;
    Ok(todo)
}

pub fn report(done: &[String]) -> String {
    format!("{ITEM} on the ground, on shelves and on Gold Skulltulas is a line of {HEARTS} small hearts: {}.", done.join(", "))
}

pub fn shown(rst: &Rst, table: &Byml, es: &[Entry], name: &str) -> Res<()> {
    let r: &Node = rows::need(table, name, ACTOR_INFO)?;
    if r.get("FmdbName").and_then(Node::as_str) != Some(FMDB) || r.get("ModelProjectName").and_then(Node::as_str) != Some(PROJECT) {
        return Err(bad(&format!("the actor row of {name} does not show the line of hearts")));
    }
    let y: Byml = Byml::parse(&sarc::get(es, &actor_file(name)).ok_or_else(|| bad(&format!("{name} has no actor parameter file")))?.data)?;
    if y.root.get(COMPONENTS).and_then(|c| c.get(MODEL_REF)).and_then(Node::as_str) != Some(local(MODEL).as_str()) {
        return Err(bad(&format!("{name} does not name the line of hearts")));
    }
    let own: Byml = Byml::parse(&sarc::get(es, MODEL).ok_or_else(|| bad(&format!("{name} lacks its model info")))?.data)?;
    if own.root.get("FmdbName").and_then(Node::as_str) != Some(FMDB) || own.root.get("ModelProjectName").and_then(Node::as_str) != Some(PROJECT) {
        return Err(bad(&format!("the model info of {name} names another model")));
    }
    if rst.get(MODEL).is_none() || rst.get(&file()).is_none() {
        return Err(bad(&format!("the model files of {name} have no size table entry")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemy_health_bars::STRIPS;
    use crate::fres::bin::name;
    use crate::fres::model::Shape;
    use crate::slice::silver_box::HEAPS;
    use crate::song_models::NAMES;

    fn real() -> Option<Romfs> {
        let p: PB = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", p.display());
            return None;
        }
        Some(Romfs::open(&p).unwrap())
    }

    fn box_x(b: &[u8], s: &Shape) -> (f64, f64) {
        let f = |o: usize| f64::from(crate::fres::bin::f32_at(b, s.boxes + o).unwrap());
        (f(0), f(12))
    }

    #[test]
    fn feat_the_model_is_five_hearts_side_by_side_under_its_own_name() {
        let Some(mut rf) = real() else { return };
        let heart: Vec<u8> = rf.read_zs(&source()).unwrap();
        let l: Line = build(&heart).unwrap();
        check(&l.bytes).unwrap();
        let (old, new): (Model, Model) = (model::read(&heart).unwrap(), model::read(&l.bytes).unwrap());
        assert_eq!((old.ns, old.nm, old.na), (1, 1, 1));
        assert_eq!((new.ns, new.nv, new.nm, new.na), (HEARTS, HEARTS, 2, 2));
        let base: &str = &old.shapes[0].name;
        let names: Vec<String> = new.shapes.iter().map(|s| s.name.clone()).collect();
        assert_eq!(names, [base.to_string(), format!("{base}_1"), format!("{base}_2"), format!("{base}_3"), dark::SHAPE.1.to_string()]);
        assert_eq!(new.shapes.iter().map(|s| s.mat).collect::<Vec<u16>>(), [0, 0, 0, 0, 1]);
        assert_eq!([0, 1].map(|i| model::mat_name(&l.bytes, &new, i).unwrap()), [dark::MATERIAL.0, dark::MATERIAL.1]);
        for (bright, dim) in dark::TEXTURES {
            for t in [bright, dim] {
                assert!(l.bytes.windows(t.len()).any(|w| w == t.as_bytes()), "{t}");
            }
        }
        let spans: Vec<(f64, f64)> = new.shapes.iter().map(|s| box_x(&l.bytes, s)).collect();
        for (i, (mid, half)) in spans.iter().enumerate() {
            assert!((mid - (i as f64 - 2.0) * STEP).abs() < 0.002, "{spans:?}");
            assert!(*half > 0.025 && 2.0 * half < STEP, "the hearts do not touch: {spans:?}");
        }
        assert!(l.min[0] < 0.0 && l.max[0] > 0.0 && (l.min[0] + l.max[0]).abs() < 0.002, "{l:?}", l = (l.min, l.max));
        let wide: f64 = l.max[0] - l.min[0];
        assert!((0.34..=0.37).contains(&wide), "{wide}");
        assert!(l.min[1] > 0.0 && l.max[1] < 0.3, "{:?} {:?}", l.min, l.max);
        eprintln!("model box {:?} {:?}, {} bytes", l.min, l.max, l.bytes.len());
    }

    #[test]
    fn feat_a_strip_shows_its_hearts_where_single_hearts_would_stand() {
        let Some(mut rf) = real() else { return };
        let heart: Vec<u8> = rf.read_zs(&source()).unwrap();
        let keys: BM<String, u64> = bfres::keys(&rf.read_zs(NAMES).unwrap()).unwrap();
        let mut alone: Vec<u8> = heart.clone();
        shift(&mut alone, &ID, BONE).unwrap();
        let (mid, half): (f64, f64) = box_x(&alone, &model::read(&alone).unwrap().shapes[0]);
        let mut seen: usize = 0;
        for s in STRIPS.iter().filter(|s| s.fmdb != dark::FMDB) {
            let l: Line = build_strip(&heart, &keys, s).unwrap();
            check(&l.bytes).unwrap();
            let new: Model = model::read(&l.bytes).unwrap();
            assert_eq!(name(&l.bytes, ptr_at(&l.bytes, new.fmdl + MODEL_NAME).unwrap()).unwrap(), s.fmdb);
            let ms: Vec<bfres::Mat> = bfres::mats(&l.bytes).unwrap();
            let read_p = |mat: &str, nm: &str| -> f32 { bfres::read1(&l.bytes, bfres::scalar(&ms, mat, keys[nm]).unwrap().at).unwrap() };
            let glow_from = |mat: &str| -> [f32; 4] { bfres::read4(&l.bytes, bfres::find(&ms, mat, keys[GLOW_FROM]).unwrap().at).unwrap() };
            assert_eq!(glow_from(dark::MATERIAL.0), [0.0, -0.03, if s.lit { -10.0 } else { 0.0 }, 0.0], "{}", s.fmdb);
            if s.quarters > 0 {
                assert_eq!(glow_from(dark::MATERIAL.1), [0.0, -0.03, 0.0, 0.0], "{}", s.fmdb);
                assert_eq!((new.ns, new.nv, new.nm, new.na), (2, 2, 2, 2), "{}", s.fmdb);
                assert_eq!([0, 1].map(|i| model::mat_name(&l.bytes, &new, i).unwrap()), [dark::MATERIAL.0, dark::MATERIAL.1]);
                assert_eq!(read_p(dark::MATERIAL.0, TRANSMISSION), 0.0);
                assert_eq!(read_p(dark::MATERIAL.0, EMISSION), LIT_EMISSION);
                assert_eq!(read_p(dark::MATERIAL.0, GUMMY_GLOW), LIT_GUMMY);
                assert_eq!(read_p(dark::MATERIAL.1, TRANSMISSION), 0.0);
                assert_eq!(read_p(dark::MATERIAL.1, EMISSION), 0.0);
                assert_eq!(read_p(dark::MATERIAL.1, GUMMY_GLOW), 0.0);
                let live = |sh: &Shape| -> usize {
                    let x: &model::Mesh = &sh.meshes[0];
                    (0..x.count / 3)
                        .filter(|t| {
                            let [a, c, d]: [u16; 3] = [0, 1, 2].map(|k| u16_at(&l.bytes, new.gpu + x.offset + 2 * (3 * t + k)).unwrap());
                            !(a == c && c == d)
                        })
                        .count()
                };
                let (lit_tris, dim_tris): (usize, usize) = (live(&new.shapes[0]), live(&new.shapes[1]));
                assert!(lit_tris > 150 && dim_tris > 150, "{} tris: {lit_tris} lit, {dim_tris} dark", s.fmdb);
                if s.quarters == 1 {
                    assert!(lit_tris < dim_tris, "1/4 has fewer bright triangles than dark: {lit_tris} vs {dim_tris}");
                    let (_, dpts): (usize, Vec<[f64; 3]>) = read_pts(&l.bytes, new.gpu, &new.vtx[1]).unwrap();
                    assert!(dpts.iter().any(|p| p[0].abs() < 0.001 && p[1] > 0.08), "1/4 dark upper cleft stays intact");
                } else if s.quarters == 3 {
                    assert!(lit_tris > dim_tris, "3/4 has more bright triangles than dark: {lit_tris} vs {dim_tris}");
                    let (_, lpts): (usize, Vec<[f64; 3]>) = read_pts(&l.bytes, new.gpu, &new.vtx[0]).unwrap();
                    assert!(lpts.iter().any(|p| p[0].abs() < 0.001 && p[1] > 0.08), "3/4 bright upper cleft stays intact");
                } else {
                    assert_eq!(lit_tris, dim_tris, "2/4 splits symmetric halves equally");
                }
            } else {
                let n: usize = s.hearts as usize;
                assert_eq!((new.ns, new.nv, new.nm, new.na), (n, n, 1, 1), "{}", s.fmdb);
                assert_eq!(model::mat_name(&l.bytes, &new, 0).unwrap(), dark::MATERIAL.0);
                assert_eq!(read_p(dark::MATERIAL.0, TRANSMISSION), 0.0, "{}", s.fmdb);
                assert_eq!(read_p(dark::MATERIAL.0, EMISSION), if s.lit { LIT_EMISSION } else { 0.0 }, "{}", s.fmdb);
                assert_eq!(read_p(dark::MATERIAL.0, GUMMY_GLOW), if s.lit { LIT_GUMMY } else { 0.0 }, "{}", s.fmdb);
                for (bright, dim) in dark::TEXTURES {
                    let has = |t: &str| -> bool { l.bytes.windows(t.len()).any(|w| w == t.as_bytes()) };
                    assert_eq!((has(bright), has(dim)), (s.lit, !s.lit), "{}", s.fmdb);
                }
                for (k, shape) in new.shapes.iter().enumerate() {
                    let (at, wide): (f64, f64) = box_x(&l.bytes, shape);
                    let want: f64 = (k as f64 - (n - 1) as f64 / 2.0) * f64::from(HEART_STEP);
                    assert!(((at - mid) * f64::from(HEART_SCALE) - want).abs() < 0.001, "{} heart {k}: {at}", s.fmdb);
                    assert!((wide - half).abs() < 0.005, "{} heart {k}: {wide}", s.fmdb);
                }
            }
            assert!(!rf.has(&model_file(PROJECT, s.fmdb)).unwrap(), "the game has no file of that name");
            seen += 1;
        }
        assert_eq!(seen, 8);
    }

    #[test]
    fn feat_the_game_finds_the_model_by_its_new_name_only() {
        let Some(mut rf) = real() else { return };
        let heart: Vec<u8> = rf.read_zs(&source()).unwrap();
        let b: Vec<u8> = build(&heart).unwrap().bytes;
        let m: Model = model::read(&b).unwrap();
        let tree: usize = ptr_at(&b, MODEL_DICT).unwrap();
        assert_eq!(name(&b, ptr_at(&b, m.fmdl + MODEL_NAME).unwrap()).unwrap(), FMDB);
        assert_eq!(name(&b, ptr_at(&b, tree + FIRST_LEAF + 8).unwrap()).unwrap(), FMDB);
        let full: String = format!("{PROJECT}.{FMDB}");
        assert_eq!(name(&b, ptr_at(&b, FILE_NAME).unwrap()).unwrap(), full);
        let chars: usize = u32_at(&b, FILE_CHARS).unwrap() as usize;
        assert_eq!(&b[chars..chars + full.len() + 1], format!("{full}\0").as_bytes());
        assert_eq!(name(&heart, ptr_at(&heart, FILE_NAME).unwrap()).unwrap(), format!("{PROJECT}.{PROJECT}"));
        let old: usize = ptr_at(&heart, MODEL_DICT).unwrap();
        assert_eq!(u32_at(&heart, old + FIRST_LEAF).unwrap(), dict::build(&[PROJECT])[1].bit);
        assert_eq!(u32_at(&b, tree + FIRST_LEAF).unwrap(), dict::build(&[FMDB])[1].bit);
        assert!(!rf.has(&file()).unwrap(), "the game has no file of that name");
    }

    #[test]
    fn feat_the_model_file_gets_a_size_entry_and_the_game_heart_keeps_its_own() {
        let Some(mut rf) = real() else { return };
        let base: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../target/hp_bar_model");
        let _ = std::fs::remove_dir_all(&base);
        let mut rst: Rst = rsizetable::load(&mut rf).unwrap();
        let was: Option<u32> = rst.get(&source());
        assert!(was.is_some() && rst.get(&file()).is_none());
        let l: Line = stage_model(&mut rf, &base, &mut rst).unwrap();
        let back: Rst = Rst::parse(&rf.zs.decompress(&rst.to_zs().unwrap()).unwrap()).unwrap();
        assert!(back.get(&file()).unwrap() as usize >= l.bytes.len() + ROOM as usize);
        assert_eq!(back.get(&source()), was);
        assert_eq!(rf.zs.decompress(&std::fs::read(base.join(file())).unwrap()).unwrap(), l.bytes);
        assert!(!base.join(source()).exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn feat_the_actor_row_gets_the_new_box_and_room_for_five_hearts() {
        let Some(mut rf) = real() else { return };
        let heart: Vec<u8> = rf.read_zs(&source()).unwrap();
        let l: Line = build(&heart).unwrap();
        let y: Byml = rf.read_byml(ACTOR_INFO).unwrap();
        let old: Node = rows::need(&y, HEART_BASE, ACTOR_INFO).unwrap().clone();
        let mut new: Node = old.clone();
        row(&mut new, &l).unwrap();
        assert_eq!(new.get("FmdbName").and_then(Node::as_str), Some(FMDB));
        assert_eq!(new.get("ModelAabbMin"), Some(&put3(l.min)));
        assert_eq!(new.get("ModelAabbMax"), Some(&put3(l.max)));
        assert_eq!(int(&new, HEAPS[0]), int(&old, HEAPS[0]) + 2 * i64::from(HEAP_MARGIN));
        assert_eq!(int(&new, HEAPS[1]), int(&old, HEAPS[1]) * HEARTS as i64);
        let mut other: Node = rows::need(&y, "TBox_Rupee_Gold", ACTOR_INFO).unwrap().clone();
        assert!(row(&mut other, &l).is_err());
    }
}
