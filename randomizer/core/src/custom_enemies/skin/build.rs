use std::path::PathBuf as PB;

use ootrr_game::bfres::{self, Mat};
use ootrr_game::tex::bntx::{self, Tex};
use ootrr_game::tex::image::Img;
use ootrr_game::tex::parts::{self as pt, Part};
use ootrr_game::tex::repaint::Count;
use ootrr_game::tex::surface;
use crate::byml::{Byml, Node};
use crate::cow_clone::rows::heap;
use crate::custom_enemies::beamos::{entry_size, model_info_file, rename_bfres_str};
use crate::custom_enemies::pack::{self as pk, Made, Tables};
use crate::error::{Error as E, Res};
use crate::flow_locations::dict_id;
use crate::modpack::Pack;
use crate::pickup_pack::closure::Pool;
use crate::pickup_pack::rows::{self, HEAP};
use crate::pickup_pack::sizes::file_size;
use crate::pickup_pack::PACK_DICT;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::sarc::{self, Entry};
use crate::staging::Out;
use crate::zs;

use super::file::{bad, load, Recolour};
use super::{anim_path, look, model_path, tex_path, Light, Look, Skin};

const PREFIX: &str = "Enemy_C_";
const WORD: &str = "Enemy";
const MODEL_INFO: &str = "ModelInfoRef";
const FMDB: &str = "FmdbName";
const PROJECT: &str = "ModelProjectName";

type Have<'a> = &'a dyn Fn(&str) -> Option<Vec<u8>>;

fn take(s: &str, n: usize) -> &str {
    &s[..s.len().min(n)]
}

pub fn code(class: &str) -> Res<String> {
    let bare: &str = class.strip_prefix(PREFIX).ok_or_else(|| bad(class, "it is not a custom enemy"))?;
    let starts: Vec<usize> = bare.char_indices().filter(|(i, c)| *i == 0 || c.is_ascii_uppercase()).map(|(i, _)| i).collect();
    let c: String = match (starts.get(1), starts.last()) {
        (Some(second), Some(last)) => format!("{}{}", take(&bare[..*second], 2), take(&bare[*last..], 2)),
        _ => take(bare, 4).to_string(),
    };
    if c.len() != 4 || !c.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(bad(class, "its name gives no four-letter code"));
    }
    Ok(c)
}

pub fn renamed(name: &str, code: &str) -> Res<String> {
    if !name.contains(WORD) {
        return Err(E::Msg(format!("custom enemy skins: {name} has no {WORD} in it to rename")));
    }
    Ok(name.replacen(WORD, &format!("C{code}"), 1))
}

pub fn check(r: &Recolour, skins: &[Skin], glow: &[Light]) -> Res<()> {
    for (t, _) in &r.skins {
        match skins.iter().find(|s| s.name == *t) {
            None => return Err(bad(&r.class, &format!("its model has no texture {t}"))),
            Some(Skin { why: Some(w), .. }) => return Err(bad(&r.class, &format!("{t} cannot be painted, as {w}"))),
            Some(_) => {}
        }
    }
    for (m, _) in &r.glow {
        match glow.iter().find(|g| g.name == *m) {
            None => return Err(bad(&r.class, &format!("its model has no material {m} with a glow strength"))),
            Some(g) => {
                if let Some(w) = g.why() {
                    return Err(bad(&r.class, &format!("the glow of {m} cannot be changed, as {w}")));
                }
            }
        }
    }
    Ok(())
}

pub fn paint(class: &str, old: &str, new: &str, raw: &[u8], parts: &[Part]) -> Res<(Vec<u8>, Count)> {
    let ts: Vec<Tex> = bntx::parse(raw)?;
    let t: &Tex = bntx::find(&ts, old).ok_or_else(|| bad(class, &format!("the file of {old} holds no texture of that name")))?;
    if let Some(i) = pt::blockless(t, parts)?.first() {
        return Err(bad(class, &format!("part {i} of {old} has an area that holds no block of the picture, so it paints nothing")));
    }
    let mut im: Img = surface::decode(raw, t)?;
    im.pick(t.comp);
    let mut b: Vec<u8> = raw.to_vec();
    rename_bfres_str(&mut b, old, new)?;
    let (n, empty): (Count, Vec<usize>) = pt::paint_file(&mut b, &im, parts)?;
    if let Some(i) = empty.first() {
        return Err(bad(class, &format!("part {i} of {old} takes no colour of the picture")));
    }
    Ok((b, n))
}

fn get(rf: &mut Romfs, have: Have, p: &str) -> Res<Option<Vec<u8>>> {
    let z: Option<Vec<u8>> = match have(p) {
        Some(z) => Some(z),
        None => rf.read_opt(p)?,
    };
    match z {
        Some(z) => Ok(Some(rf.zs.decompress(&z)?)),
        None => Ok(None),
    }
}

pub(super) fn taken(rf: &mut Romfs, have: Have, m: &Made, class: &str, p: &str) -> Res<()> {
    if rf.has(p)? || have(p).is_some() || m.outs.iter().any(|o| o.path == p) {
        return Err(bad(class, &format!("{p} is taken")));
    }
    Ok(())
}

pub(super) fn note(class: &str, name: &str, skins: usize, all: &Count, glow: usize) -> String {
    let n = |k: usize, what: &str| format!("{k} {what}{}", if k == 1 { "" } else { "s" });
    let mut parts: Vec<String> = Vec::new();
    if skins > 0 {
        let share: f64 = if all.blocks == 0 { 0.0 } else { all.skipped as f64 * 100.0 / all.blocks as f64 };
        parts.push(format!("{} painted, {share:.1}% of its blocks could not be painted", n(skins, "skin")));
    }
    if glow > 0 {
        parts.push(format!("{} changed", n(glow, "glow strength")));
    }
    format!("{class} wears {name}: {}", parts.join("; "))
}

fn entry<'a>(es: &'a [Entry], p: &str) -> Res<&'a Entry> {
    es.iter().find(|e| e.name == p).ok_or_else(|| E::Msg(format!("custom enemy skins: the pack has no {p}")))
}

fn row<'a>(y: &'a mut Byml, class: &str) -> Res<&'a mut Node> {
    let rs: &mut Vec<Node> = y.root.as_arr_mut().ok_or(E::Format("custom enemy skins: the actor table is not a row list"))?;
    rs.iter_mut().find(|r| rows::id(r) == Some(class)).ok_or_else(|| E::Msg(format!("custom enemy skins: {class} has no actor row")))
}

fn one(rf: &mut Romfs, have: Have, rst: &Rst, r: &Recolour, t: &mut Tables, m: &mut Made) -> Res<String> {
    let class: &str = &r.class;
    let c: String = code(class)?;
    let pz: Vec<u8> = have(&pk::pack_of(class)).ok_or_else(|| bad(class, "its pack was not written"))?;
    let pid: u32 = dict_id(&pz).unwrap_or(PACK_DICT);
    let praw: Vec<u8> = rf.zs.decompress(&pz)?;
    let mut es: Vec<Entry> = sarc::parse(&praw)?;
    let mut pool: Pool = Pool::default();
    pool.add_pack(&es)?;
    let want: Vec<String> = r.skins.iter().map(|s| s.0.clone()).collect();
    let l: Look = look(&mut |p: &str| get(rf, have, p), &pool, class, Some(&want))?;
    check(r, &l.skins, &l.glow)?;
    let split: bool = r.skins.iter().any(|(n, _)| l.in_own.contains(n));
    let fmdb_new: String = renamed(&l.fmdb, &c)?;
    let project_new: String = if split { renamed(&l.project, &c)? } else { l.project.clone() };
    let src: String = model_path(&l.project, &l.fmdb);
    let dst: String = model_path(&project_new, &fmdb_new);
    taken(rf, have, m, class, &dst)?;
    let mut mnew: Vec<u8> = l.model.clone();
    let mut anew: Vec<u8> = l.own.clone().unwrap_or_default();
    let mut all: Count = Count::default();
    for (old, parts) in &r.skins {
        let tsrc: String = tex_path(old);
        let new: String = renamed(old, &c)?;
        let tdst: String = tex_path(&new);
        taken(rf, have, m, class, &tdst)?;
        if l.in_model.contains(old) {
            rename_bfres_str(&mut mnew, old, &new)?;
        }
        if l.in_own.contains(old) {
            rename_bfres_str(&mut anew, old, &new)?;
        }
        let tz: Vec<u8> = pk::read_z(rf, have, &tsrc)?;
        let traw: Vec<u8> = rf.zs.decompress(&tz)?;
        let (tnew, n): (Vec<u8>, Count) = paint(class, old, &new, &traw, parts)?;
        all.blocks += n.blocks;
        all.skipped += n.skipped;
        let near: [(String, usize); 1] = [(tsrc.clone(), traw.len())];
        m.sizes.push((tdst.clone(), entry_size(rst, &near, &tdst, &tnew, &tsrc, traw.len())?));
        m.outs.push(Out { path: tdst, z: zs::compress_raw(&tnew, dict_id(&tz))?, old: 0, new: tnew.len() });
    }
    let ms: Vec<Mat> = bfres::mats(&mnew)?;
    for (mat, v) in &r.glow {
        let at: usize = bfres::scalar(&ms, mat, l.key).ok_or_else(|| bad(class, &format!("its model has no material {mat} with a glow strength")))?.at;
        bfres::write1(&mut mnew, at, *v)?;
    }
    rename_bfres_str(&mut mnew, &l.fmdb, &fmdb_new)?;
    rename_bfres_str(&mut mnew, &format!("{}.{}", l.project, l.fmdb), &format!("{project_new}.{fmdb_new}"))?;
    if split {
        let asrc: String = anim_path(&l.project);
        let adst: String = anim_path(&project_new);
        taken(rf, have, m, class, &adst)?;
        rename_bfres_str(&mut anew, &format!("{}.anim", l.project), &format!("{project_new}.anim"))?;
        let asz: u32 = rst.get(&asrc).ok_or_else(|| E::Msg(format!("custom enemy skins: {asrc} has no size table entry")))?;
        m.sizes.push((adst.clone(), asz.max(anew.len() as u32)));
        m.outs.push(Out { path: adst, z: zs::compress_raw(&anew, rf.read_opt(&asrc)?.as_deref().and_then(dict_id))?, old: 0, new: anew.len() });
    }
    let msz: u32 = rst.get(&src).ok_or_else(|| E::Msg(format!("custom enemy skins: {src} has no size table entry")))?;
    m.sizes.push((dst.clone(), msz.max(mnew.len() as u32)));
    m.outs.push(Out { path: dst, z: zs::compress_raw(&mnew, rf.read_opt(&src)?.as_deref().and_then(dict_id))?, old: 0, new: mnew.len() });
    let near: Vec<(String, usize)> = es.iter().map(|e| (e.name.clone(), e.data.len())).collect();
    let mi_new: String = model_info_file(class);
    let mut y: Byml = pool.byml(&l.mi)?;
    y.root.set(FMDB, Node::Str(fmdb_new.clone()));
    if split {
        y.root.set(PROJECT, Node::Str(project_new.clone()));
    }
    let mi_data: Vec<u8> = y.write()?;
    let mi_len: usize = entry(&es, &l.mi)?.data.len();
    m.sizes.push((mi_new.clone(), entry_size(rst, &near, &mi_new, &mi_data, &l.mi, mi_len)?));
    if l.mi == mi_new {
        for e in es.iter_mut().filter(|e| e.name == mi_new) {
            e.data = mi_data.clone();
        }
    } else {
        if es.iter().any(|e| e.name == mi_new) {
            return Err(bad(class, &format!("its pack already holds {mi_new}")));
        }
        let own: String = pk::actor_file(class);
        let mut a: Byml = Byml::parse(&entry(&es, &own)?.data)?;
        a.root.get_mut("Components").ok_or_else(|| bad(class, &format!("{own} has no Components")))?.set(MODEL_INFO, Node::Str(format!("?{mi_new}")));
        let a_data: Vec<u8> = a.write()?;
        m.sizes.push((own.clone(), file_size(rst, &near, &own, a_data.len())?));
        for e in es.iter_mut().filter(|e| e.name == own) {
            e.data = a_data.clone();
        }
        es.push(Entry { name: mi_new, data: mi_data });
    }
    let raw: Vec<u8> = sarc::write(&es)?;
    pk::packed(m, class, &raw, pid)?;
    let h: i32 = heap(rows::own_heap(&t.info, class)?, praw.len(), raw.len())?;
    let rw: &mut Node = row(&mut t.info, class)?;
    let v: Node = match rw.get(HEAP) {
        Some(Node::U32(_)) => Node::U32(h.max(0) as u32),
        _ => Node::I32(h),
    };
    rw.set(HEAP, v);
    rw.set(FMDB, Node::Str(fmdb_new));
    if split {
        rw.set(PROJECT, Node::Str(project_new));
    }
    Ok(note(class, &r.name, r.skins.len(), &all, r.glow.len()))
}

pub fn stage(rf: &mut Romfs, have: Have, rst: &Rst, on: &[&Recolour]) -> Res<(Made, Vec<String>)> {
    let mut m: Made = Made::default();
    let mut lines: Vec<String> = Vec::new();
    let mut t: Tables = Tables::load(rf, have)?;
    for r in on {
        lines.push(one(rf, have, rst, r, &mut t, &mut m)?);
    }
    t.outs(&mut m.outs)?;
    Ok((m, lines))
}

pub fn write_with(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>, all: &[Recolour]) -> Res<(usize, Vec<String>)> {
    let root: PB = pk.work.join("romfs");
    let on: Vec<&Recolour> = all.iter().filter(|r| root.join(pk::pack_of(&r.class)).is_file()).collect();
    if on.is_empty() {
        return Ok((0, Vec::new()));
    }
    let mut lines: Vec<String> = Vec::new();
    let n: usize = pk::write_staged(rf, pk, rst, "custom enemy skins: no size table", |rf, have, t| {
        let (m, l): (Made, Vec<String>) = stage(rf, have, t, &on)?;
        lines = l;
        Ok(m)
    })?;
    Ok((n, lines))
}

pub fn write(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>) -> Res<(usize, Vec<String>)> {
    write_with(rf, pk, rst, &load()?)
}
