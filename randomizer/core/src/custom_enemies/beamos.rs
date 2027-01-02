use std::collections::BTreeMap as BM;

use ootrr_game::bfres::{self, Mat};
use ootrr_game::tex::repaint;
use crate::byml::{Byml, Node};
use crate::cow_clone::rows::heap;
pub use crate::custom_enemies::pack::{actor_file, pack_of};
use crate::custom_enemies::pack::{self, current, Made};
use crate::error::{Error as E, Res};
use crate::fight::apply as fa;
use crate::fight::recipe::{parse, Layers, Recipe};
use crate::flow_locations::dict_id;
use crate::modpack::Pack;
use crate::pickup_pack::rows::{ACTOR_INFO, GAME_ACTOR_INFO};
use crate::pickup_pack::sizes::file_size;
use crate::pickup_pack::tag::{Table, TAG};
use crate::pickup_pack::PACK_DICT;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::sarc::{self, Entry};
use crate::staging::Out;
use crate::zs;

pub const BASE: &str = "Enemy_Beamos";
pub const CLASS: &str = "Enemy_C_BeamosLongRange";
pub const FMDB: &str = "Enemy_CBeamo";
pub const AI_FILE: &str = "AI/Enemy_Beamos.root.ainb";
pub const AI_DST: &str = "AI/Enemy_C_BeamosLongRange.root.ainb";
pub const AI_ROOT_OLD: &str = "Work/AI/Root/Enemy_Beamos.root.ain";
pub const AI_ROOT_NEW: &str = "Work/AI/Root/Enemy_C_BeamosLongRange.root.ain";
pub const STATUE_KEY: &str = "OotrrBeamosStatue";
pub const WOKEN_KEY: &str = "OotrrBeamosWoken";
pub const WAKE_CENTER: [f32; 3] = [99.25, 103.94, -34.0];
pub const WAKE_RADIUS: f32 = 5.5;
pub const RANGE: f32 = 14.0;
pub const ANGLE: f32 = 60.0;
pub const MODEL_SRC: &str = "Model/Enemy_Beamos.Enemy_Beamos.bfres.zs";
pub const MODEL_DST: &str = "Model/Enemy_Beamos.Enemy_CBeamo.bfres.zs";
pub const BODY_TEX_SRC: &str = "Tex/Mt_Body_Enemy_Beamos_Alb.bntx.zs";
pub const BODY_TEX_DST: &str = "Tex/Mt_Body_Enemy_CBeamo_Alb.bntx.zs";
pub const MECHA_TEX_SRC: &str = "Tex/Mt_Mecha_Enemy_Beamos_Alb.bntx.zs";
pub const MECHA_TEX_DST: &str = "Tex/Mt_Mecha_Enemy_CBeamo_Alb.bntx.zs";
pub const BODY_TEX_OLD: &str = "Mt_Body_Enemy_Beamos_Alb";
pub const BODY_TEX_NEW: &str = "Mt_Body_Enemy_CBeamo_Alb";
pub const MECHA_TEX_OLD: &str = "Mt_Mecha_Enemy_Beamos_Alb";
pub const MECHA_TEX_NEW: &str = "Mt_Mecha_Enemy_CBeamo_Alb";
pub const SHADER_NAMES: &str = "Shader/ExternalBinaryString.bfres.zs";
const STONE_MATS: [&str; 4] = ["Mt_Body", "Mt_Body_Visibility", "Mt_Mecha", "Mt_Mecha_Visibility"];
const STONE_PETRIFY_RATIO: f32 = 0.90;
const STONE_DIRT_RATIO: f32 = 0.15;
const STONE_PETRIFY_COLOR: [f32; 4] = [0.44, 0.45, 0.48, 1.0];
const STONE_ALBEDO_TINT: [f32; 4] = [0.88, 0.90, 0.94, 1.0];
const RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_BeamosLongRange.json");

pub fn sight_file(name: &str) -> String {
    format!("Component/PerceptionReceiverParam/{name}.game__component__PerceptionReceiverParam.bgyml")
}

pub fn model_info_file(name: &str) -> String {
    format!("Component/ModelInfo/{name}.engine__component__ModelInfo.bgyml")
}

pub fn ai_info_file(name: &str) -> String {
    format!("AI/AIInfo/{name}.engine__actor__AIInfo.bgyml")
}

pub fn bb_info_file(name: &str) -> String {
    format!("Component/Blackboard/BlackboardInfo/{name}.engine__component__BlackboardInfo.bgyml")
}

pub fn bb_table_file(name: &str) -> String {
    format!("Component/Blackboard/BlackboardParamTable/{name}.engine__component__BlackboardParamTable.bgyml")
}

pub fn own() -> [String; 7] {
    [
        actor_file(CLASS),
        sight_file(CLASS),
        model_info_file(CLASS),
        ai_info_file(CLASS),
        bb_info_file(CLASS),
        bb_table_file(CLASS),
        AI_DST.to_string(),
    ]
}

pub fn placed(rf: &mut Romfs, outs: &[Out]) -> Res<Vec<&'static str>> {
    crate::custom_enemies::pack::placed_of(rf, outs, &[CLASS])
}

fn unwork(p: &str) -> Option<String> {
    let rel: &str = p.strip_prefix("Work/")?;
    match rel.strip_suffix(".gyml") {
        Some(stem) => Some(format!("{stem}.bgyml")),
        None => Some(rel.to_string()),
    }
}

fn get<'a>(es: &'a [Entry], p: &str) -> Res<&'a Entry> {
    es.iter().find(|e| e.name == p).ok_or_else(|| E::Msg(format!("temple beamos: the {BASE} pack has no {p}, the game files differ")))
}

pub fn model_info(base: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(base)?;
    if y.root.get("FmdbName").and_then(|v| v.as_str()) != Some(BASE) || y.root.get("ModelProjectName").and_then(|v| v.as_str()) != Some(BASE) {
        return Err(E::Msg(format!("temple beamos: model info does not name {BASE}.{BASE}")));
    }
    y.root.set("FmdbName", Node::Str(FMDB.to_string()));
    y.write()
}

pub fn rename_bfres_str(d: &mut [u8], old: &str, new: &str) -> Res<()> {
    if old.len() != new.len() {
        return Err(E::Msg(format!("custom enemies: the copy name {new} must be as long as {old}")));
    }
    let mut want: Vec<u8> = (old.len() as u16).to_le_bytes().to_vec();
    want.extend_from_slice(old.as_bytes());
    want.push(0);
    let hits: Vec<usize> = d.windows(want.len()).enumerate().filter(|(_, w)| *w == want.as_slice()).map(|(i, _)| i).collect();
    if hits.is_empty() {
        return Err(E::Msg(format!("custom enemies: the file to copy holds no name {old}")));
    }
    for at in hits {
        d[at + 2..at + 2 + new.len()].copy_from_slice(new.as_bytes());
    }
    Ok(())
}

pub fn recolor_model(raw: &[u8], keys: &BM<String, u64>) -> Res<Vec<u8>> {
    let ms: Vec<Mat> = bfres::mats(raw)?;
    let k_petrify_ratio: u64 = *keys.get("p_death_petrified_ratio").ok_or(E::Format("temple beamos: shader keys lack p_death_petrified_ratio"))?;
    let k_petrify_color: u64 = *keys.get("p_death_petrified_color").ok_or(E::Format("temple beamos: shader keys lack p_death_petrified_color"))?;
    let k_dirt_ratio: u64 = *keys.get("p_dirt_ratio").ok_or(E::Format("temple beamos: shader keys lack p_dirt_ratio"))?;
    let k_albedo: u64 = *keys.get("ns_param_color0").ok_or(E::Format("temple beamos: shader keys lack ns_param_color0"))?;
    let mut out: Vec<u8> = raw.to_vec();
    for name in STONE_MATS {
        let p_ratio: &bfres::Param = bfres::scalar(&ms, name, k_petrify_ratio).ok_or_else(|| E::Msg(format!("temple beamos: {name} lacks p_death_petrified_ratio")))?;
        let p_color: &bfres::Param = bfres::find(&ms, name, k_petrify_color).ok_or_else(|| E::Msg(format!("temple beamos: {name} lacks p_death_petrified_color")))?;
        let p_dirt: &bfres::Param = bfres::scalar(&ms, name, k_dirt_ratio).ok_or_else(|| E::Msg(format!("temple beamos: {name} lacks p_dirt_ratio")))?;
        let p_alb: &bfres::Param = bfres::find(&ms, name, k_albedo).ok_or_else(|| E::Msg(format!("temple beamos: {name} lacks ns_param_color0")))?;
        bfres::write1(&mut out, p_ratio.at, STONE_PETRIFY_RATIO)?;
        bfres::write4(&mut out, p_color.at, STONE_PETRIFY_COLOR)?;
        bfres::write1(&mut out, p_dirt.at, STONE_DIRT_RATIO)?;
        bfres::write4(&mut out, p_alb.at, STONE_ALBEDO_TINT)?;
    }
    rename_bfres_str(&mut out, BASE, FMDB)?;
    let pair_old: String = format!("{BASE}.{BASE}");
    let pair_new: String = format!("{BASE}.{FMDB}");
    rename_bfres_str(&mut out, &pair_old, &pair_new)?;
    rename_bfres_str(&mut out, BODY_TEX_OLD, BODY_TEX_NEW)?;
    rename_bfres_str(&mut out, MECHA_TEX_OLD, MECHA_TEX_NEW)?;
    Ok(out)
}

fn stone_gray(rgb: [u8; 3]) -> [u8; 3] {
    let lum: u32 = (54 * u32::from(rgb[0]) + 183 * u32::from(rgb[1]) + 19 * u32::from(rgb[2])) >> 8;
    [((lum * 56) / 100).min(255) as u8, ((lum * 59) / 100).min(255) as u8, ((lum * 65) / 100).min(255) as u8]
}

pub fn stone_tex(raw: &[u8], old: &str, new: &str) -> Res<Vec<u8>> {
    let mut out: Vec<u8> = raw.to_vec();
    rename_bfres_str(&mut out, old, new)?;
    repaint::repaint(&mut out, &stone_gray)?;
    Ok(out)
}

fn apply_reskin_pack(base: &[Entry], es: &mut Vec<Entry>) -> Res<()> {
    let mi_dst: String = model_info_file(CLASS);
    es.push(Entry { name: mi_dst.clone(), data: model_info(&get(base, &model_info_file(BASE))?.data)? });
    let actor_path: String = actor_file(CLASS);
    let actor_e: &mut Entry = es.iter_mut().find(|e| e.name == actor_path).ok_or(E::Format("temple beamos: actor param missing after apply"))?;
    let mut ay: Byml = Byml::parse(&actor_e.data)?;
    let comps: &mut Node = ay.root.get_mut("Components").ok_or(E::Format("temple beamos: actor param has no Components"))?;
    comps.set("ModelInfoRef", Node::Str(format!("?{mi_dst}")));
    actor_e.data = ay.write()?;
    Ok(())
}

fn parent_path(data: &[u8]) -> Option<String> {
    let y: Byml = Byml::parse(data).ok()?;
    let p: &str = y.root.get("$parent")?.as_str()?;
    unwork(p)
}

pub(crate) fn entry_size(rst: &Rst, near: &[(String, usize)], path: &str, data: &[u8], src_path: &str, src_len: usize) -> Res<u32> {
    let own_sz: u32 = file_size(rst, near, path, data.len())?;
    let src_rst: u32 = rst.get(src_path).ok_or_else(|| E::Msg(format!("custom enemies: {src_path} has no size table entry")))?;
    let grow: usize = data.len().saturating_sub(src_len);
    let pad_grow: u32 = if grow == 0 { 0 } else { ((grow + 63) & !63) as u32 };
    let from_src: u32 = src_rst.saturating_add(pad_grow);
    let base_sz: u32 = own_sz.max(from_src);
    match parent_path(data) {
        Some(par) => {
            let par_rst: u32 = rst.get(&par).ok_or_else(|| E::Msg(format!("custom enemies: the parent {par} has no size table entry")))?;
            Ok(own_sz.saturating_add(par_rst).max(base_sz))
        }
        None => Ok(base_sz),
    }
}

fn rows_heap(info: &mut Byml, game: &mut Byml, base_len: usize, len: usize, extra: i32) -> Res<usize> {
    pack::rows_by("temple beamos", info, game, BASE, CLASS, |own| heap(own.saturating_add(extra), base_len, len), &[("FmdbName", Node::Str(FMDB.to_string()))])
}

pub fn rows(info: &mut Byml, game: &mut Byml, base_len: usize, len: usize) -> Res<usize> {
    rows_heap(info, game, base_len, len, 0)
}

pub fn tags(t: &mut Table) -> Res<()> {
    let own_tags: Vec<String> = t.tags_of(BASE);
    if own_tags.is_empty() {
        return Err(E::Msg(format!("temple beamos: {BASE} has no tag row, the game files differ")));
    }
    if t.find(CLASS).is_some() {
        return Err(E::Msg(format!("temple beamos: the tag table already holds {CLASS}")));
    }
    t.insert(CLASS, &own_tags)?;
    Ok(())
}

pub fn stage_with(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, layers: &Layers) -> Res<Made> {
    let mut m: Made = Made::default();
    if rf.has(&pack_of(CLASS))? {
        return Err(E::Msg(format!("temple beamos: the game already ships {CLASS}")));
    }
    let bz: Vec<u8> = pack::read_z(rf, have, &pack_of(BASE))?;
    let braw: Vec<u8> = rf.zs.decompress(&bz)?;
    let base: Vec<Entry> = sarc::parse(&braw)?;
    let pid: u32 = dict_id(&bz).unwrap_or(PACK_DICT);
    let r: Recipe = parse(RECIPE).map_err(|e| E::Msg(format!("temple beamos recipe: {e}")))?;
    let r: Recipe = layers.resolve(&r).map_err(|e| E::Msg(e.to_string()))?;
    let mut ap: fa::Applied = fa::apply_with_cards(&base, &r, rf, have, layers.cards.as_ref()).map_err(|f| E::Msg(f.to_string()))?;
    m.outs.extend(crate::difficulty::fx::bone_stage(rf, have, &ap.elink_adds)?);
    apply_reskin_pack(&base, &mut ap.entries)?;
    let raw: Vec<u8> = sarc::write(&ap.entries)?;
    let mut near: Vec<(String, usize)> = base.iter().map(|e| (e.name.clone(), e.data.len())).collect();
    near.extend(ap.peers.iter().cloned());
    let ai_len: usize = ap.peers.iter().find(|(p, _)| p == AI_FILE).map_or(0, |(_, l)| *l);
    let pairs: [(String, String, usize); 7] = [
        (actor_file(CLASS), actor_file(BASE), get(&base, &actor_file(BASE))?.data.len()),
        (sight_file(CLASS), sight_file(BASE), get(&base, &sight_file(BASE))?.data.len()),
        (model_info_file(CLASS), model_info_file(BASE), get(&base, &model_info_file(BASE))?.data.len()),
        (ai_info_file(CLASS), ai_info_file(BASE), get(&base, &ai_info_file(BASE))?.data.len()),
        (bb_info_file(CLASS), bb_info_file(BASE), get(&base, &bb_info_file(BASE))?.data.len()),
        (bb_table_file(CLASS), bb_table_file(BASE), get(&base, &bb_table_file(BASE))?.data.len()),
        (AI_DST.to_string(), AI_FILE.to_string(), ai_len),
    ];
    for (dst, src, src_len) in &pairs {
        let data: &[u8] = &get(&ap.entries, dst)?.data;
        m.sizes.push((dst.clone(), entry_size(rst, &near, dst, data, src, *src_len)?));
    }
    for p in &ap.own {
        if !m.sizes.iter().any(|(k, _)| k == p) {
            let len: usize = get(&ap.entries, p)?.data.len();
            m.sizes.push((p.clone(), file_size(rst, &near, p, len)?));
        }
    }
    pack::packed(&mut m, CLASS, &raw, pid)?;
    let mz: Vec<u8> = pack::read_z(rf, have, MODEL_SRC)?;
    let mid: Option<u32> = dict_id(&mz);
    let mraw: Vec<u8> = rf.zs.decompress(&mz)?;
    let skeys: BM<String, u64> = bfres::keys(&rf.read_zs(SHADER_NAMES)?)?;
    let mnew: Vec<u8> = recolor_model(&mraw, &skeys)?;
    let msz: u32 = rst.get(MODEL_SRC).unwrap_or(mnew.len() as u32);
    m.sizes.push((MODEL_DST.to_string(), msz));
    m.outs.push(Out { path: MODEL_DST.to_string(), z: zs::compress_raw(&mnew, mid)?, old: 0, new: mnew.len() });
    for (src, dst, old_n, new_n) in [
        (BODY_TEX_SRC, BODY_TEX_DST, BODY_TEX_OLD, BODY_TEX_NEW),
        (MECHA_TEX_SRC, MECHA_TEX_DST, MECHA_TEX_OLD, MECHA_TEX_NEW),
    ] {
        let tz: Vec<u8> = match have(src) {
            Some(z) => z,
            None => rf.read(src)?,
        };
        let tid: Option<u32> = dict_id(&tz);
        let traw: Vec<u8> = rf.zs.decompress(&tz)?;
        let tnew: Vec<u8> = stone_tex(&traw, old_n, new_n)?;
        let near_tex: [(String, usize); 1] = [(src.to_string(), traw.len())];
        let tsz: u32 = entry_size(rst, &near_tex, dst, &tnew, src, traw.len())?;
        m.sizes.push((dst.to_string(), tsz));
        m.outs.push(Out { path: dst.to_string(), z: zs::compress_raw(&tnew, tid)?, old: 0, new: tnew.len() });
    }
    let (iraw, iid): (Vec<u8>, u32) = current(rf, have, ACTOR_INFO)?;
    let (graw_i, gid): (Vec<u8>, u32) = current(rf, have, GAME_ACTOR_INFO)?;
    let mut info: Byml = Byml::parse(&iraw)?;
    let mut game: Byml = Byml::parse(&graw_i)?;
    rows_heap(&mut info, &mut game, braw.len(), raw.len(), ap.heap_extra)?;
    let (traw, tid): (Vec<u8>, u32) = current(rf, have, TAG)?;
    let mut t: Table = Table::parse(&traw)?;
    tags(&mut t)?;
    let projectiles: Vec<(String, Option<String>)> = fa::stage_extra_packs(
        rf,
        have,
        rst,
        &mut m.outs,
        &mut m.sizes,
        &mut m.grown,
        &mut info,
        &mut game,
        &mut t,
        ap.extra_packs,
    )?;
    for (p, y, old, id) in [(ACTOR_INFO, &info, iraw.len(), iid), (GAME_ACTOR_INFO, &game, graw_i.len(), gid)] {
        let out: Vec<u8> = y.write()?;
        m.outs.push(Out { path: p.to_string(), z: zs::compress_raw(&out, Some(id))?, old, new: out.len() });
    }
    let tout: Vec<u8> = t.write()?;
    m.outs.push(Out { path: TAG.to_string(), z: zs::compress_raw(&tout, Some(tid))?, old: traw.len(), new: tout.len() });
    m.records.push(fa::StageRecord {
        enemy: CLASS.to_string(),
        base: BASE.to_string(),
        in_place: false,
        projectiles,
        gamedata_flags: crate::difficulty::enhance_enemies::collect_gamedata_flags(&r.changes),
    });
    Ok(m)
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst) -> Res<Made> {
    stage_with(rf, have, rst, &Layers::default())
}

pub fn write(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>, layers: &Layers) -> Res<(usize, Vec<fa::StageRecord>)> {
    pack::write_staged_records(rf, pk, rst, "temple beamos: no size table", |rf, have, t| stage_with(rf, have, t, layers))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf as PB;
    use crate::ainb::{audit, Ainb, Plug};
    use crate::custom_enemies::leevers::GLOBAL;
    use crate::pickup_pack::rows;
    use crate::rsizetable;

    const AI_NODE_RIGID_BODY: usize = 95;
    const AI_NODE_STATE: usize = 15;
    const AI_NODE_ACTIVE: usize = 3;
    const AI_PLUG_UPDATE: usize = 1;
    const AI_PLUG_LEAVE: usize = 2;

    fn root() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::path();
        if p.join("Pack/Actor").is_dir() { Some(p) } else { None }
    }

    fn base(rf: &mut Romfs) -> Vec<Entry> {
        sarc::parse(&rf.read_zs(&pack_of(BASE)).unwrap()).unwrap()
    }

    fn vanilla_ai(rf: &mut Romfs) -> Vec<u8> {
        let gs: Vec<Entry> = sarc::parse(&rf.read_zs(GLOBAL).unwrap()).unwrap();
        get(&gs, AI_FILE).unwrap().data.clone()
    }

    fn number(y: &Byml, k: &str) -> f32 {
        match y.root.get("SightParam").and_then(|s| s.get(k)) {
            Some(Node::F32(v)) => *v,
            other => panic!("no number {k}: {other:?}"),
        }
    }

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    #[test]
    fn the_clone_adds_seven_files_and_tunes_sight_and_ai() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let b: Vec<Entry> = base(&mut rf);
        let t: Rst = rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &none, &t).unwrap();
        let packed: Vec<Entry> = sarc::parse(&rf.zs.decompress(&m.outs.iter().find(|o| o.path == pack_of(CLASS)).unwrap().z).unwrap()).unwrap();
        assert_eq!(packed.len(), b.len() + 7);
        for e in &b {
            assert_eq!(get(&packed, &e.name).unwrap().data, e.data, "{}", e.name);
        }
        let was: Byml = Byml::parse(&get(&b, &sight_file(BASE)).unwrap().data).unwrap();
        let now: Byml = Byml::parse(&get(&packed, &sight_file(CLASS)).unwrap().data).unwrap();
        assert!(number(&was, "DiscoverHorizontalRange") < 9.5 && number(&now, "DiscoverHorizontalRange") > 9.5);
        assert_eq!(number(&now, "DiscoverHorizontalRange"), RANGE);
        assert_eq!(number(&now, "DiscoverAngle"), ANGLE);
        let a: Byml = Byml::parse(&get(&packed, &actor_file(CLASS)).unwrap().data).unwrap();
        assert_eq!(a.root.get("Components").and_then(|c| c.get("PerceptionReceiverRef")).and_then(|v| v.as_str()), Some(format!("?{}", sight_file(CLASS)).as_str()));
        assert_eq!(a.root.get("Components").and_then(|c| c.get("ModelInfoRef")).and_then(|v| v.as_str()), Some(format!("?{}", model_info_file(CLASS)).as_str()));
        assert_eq!(a.root.get("Components").and_then(|c| c.get("AIInfoRef")).and_then(|v| v.as_str()), Some(format!("?{}", ai_info_file(CLASS)).as_str()));
        assert_eq!(a.root.get("Components").and_then(|c| c.get("BlackboardRef")).and_then(|v| v.as_str()), Some(format!("?{}", bb_info_file(CLASS)).as_str()));
        let mi: Byml = Byml::parse(&get(&packed, &model_info_file(CLASS)).unwrap().data).unwrap();
        assert_eq!(mi.root.get("FmdbName").and_then(|v| v.as_str()), Some(FMDB));
        assert_eq!(mi.root.get("ModelProjectName").and_then(|v| v.as_str()), Some(BASE));
        let aii: Byml = Byml::parse(&get(&packed, &ai_info_file(CLASS)).unwrap().data).unwrap();
        assert_eq!(aii.root.get("RootAIRef").and_then(|v| v.as_str()), Some(AI_ROOT_NEW));
        let bbi: Byml = Byml::parse(&get(&packed, &bb_info_file(CLASS)).unwrap().data).unwrap();
        let Node::Arr(tbls) = bbi.root.get("BlackboardParamTables").unwrap() else { panic!() };
        assert_eq!(tbls.last().and_then(|v| v.as_str()), Some(pack::work(&bb_table_file(CLASS)).as_str()));
        let bbt: Byml = Byml::parse(&get(&packed, &bb_table_file(CLASS)).unwrap().data).unwrap();
        let Node::Arr(bools) = bbt.root.get("BlackboardParamBoolArray").unwrap() else { panic!() };
        let st: &Node = bools.iter().find(|n| n.get("BBKey").and_then(|v| v.as_str()) == Some(STATUE_KEY)).unwrap();
        let wk: &Node = bools.iter().find(|n| n.get("BBKey").and_then(|v| v.as_str()) == Some(WOKEN_KEY)).unwrap();
        assert_eq!(st.get("InitVal"), Some(&Node::Bool(false)));
        assert_eq!(st.get("IsInstanceParam"), Some(&Node::Bool(true)));
        assert_eq!(wk.get("InitVal"), Some(&Node::Bool(false)));
        assert_eq!(wk.get("IsInstanceParam"), Some(&Node::Bool(false)));
    }

    #[test]
    fn the_statue_ai_gates_sleep_and_round_trips_cleanly() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let ai_raw: Vec<u8> = vanilla_ai(&mut rf);
        let out: Vec<u8> = fa::behaviors::patch_beamos_statue_ai(
            &ai_raw,
            "Enemy_C_BeamosLongRange.root",
            STATUE_KEY,
            WOKEN_KEY,
            WAKE_CENTER,
            WAKE_RADIUS,
            "Sleep_St",
            2,
            0,
            true,
        )
        .unwrap();
        let g: Ainb = Ainb::parse(&out).unwrap();
        assert!(audit(&g).is_empty(), "{:?}", audit(&g));
        assert_eq!(g.write().unwrap(), out);
        assert_eq!(crate::ainb::title(&g), Some("Enemy_C_BeamosLongRange.root"));
        assert_eq!(g.find_els("QueryNaviGetPlayerPosAndRot").len(), 1);
        assert_eq!(g.find_els("QueryMathCalcVectorDistance").len(), 1);
        assert_eq!(g.find_els("QueryMathLessOrEqualF32").len(), 2);
        assert_eq!(g.params[AI_NODE_STATE].plugs[AI_PLUG_UPDATE].a, g.params[AI_NODE_STATE].plugs[AI_PLUG_LEAVE].a);
        let gate: usize = g.params[AI_NODE_STATE].plugs[AI_PLUG_UPDATE].a as usize;
        assert_eq!(g.el_type(gate), 7);
        let gp: &[Plug] = &g.params[gate].plugs;
        assert_eq!(gp[2].a as usize, AI_NODE_ACTIVE);
        assert_ne!(gp[1].a as usize, AI_NODE_ACTIVE);
        let rb_plugs: &[Plug] = &g.params[AI_NODE_RIGID_BODY].plugs;
        let cloned_rb: usize = rb_plugs
            .iter()
            .filter(|p| p.a as usize != 93 && g.pool.get(p.b) == Some("MainBody"))
            .map(|p| p.a as usize)
            .next()
            .expect("missing group-0 feed plug on AI_NODE_RIGID_BODY");
        assert_eq!(g.el_name(cloned_rb), "OneShotPhysicsChangeRigidBodyMotionTypeEntity");
        assert!(g.params[cloned_rb].plugs.is_empty());
    }

    #[test]
    fn every_clone_parent_entry_covers_its_parent_and_vanilla_stays_untouched() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let t: Rst = rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &none, &t).unwrap();
        assert!(m.outs.iter().all(|o| o.path != pack_of(BASE) && o.path != MODEL_SRC && o.path != BODY_TEX_SRC && o.path != MECHA_TEX_SRC && o.path != GLOBAL));
        assert!(m.outs.iter().any(|o| o.path == pack_of(CLASS)));
        assert!(m.outs.iter().any(|o| o.path == BODY_TEX_DST) && m.outs.iter().any(|o| o.path == MECHA_TEX_DST));
        let bto: &Out = m.outs.iter().find(|o| o.path == BODY_TEX_DST).unwrap();
        let btraw: Vec<u8> = rf.zs.decompress(&bto.z).unwrap();
        assert_eq!(ootrr_game::tex::bntx::parse(&btraw).unwrap()[0].name, BODY_TEX_NEW);
        assert!(m.sizes.iter().any(|(p, sz)| p == BODY_TEX_DST && *sz >= btraw.len() as u32));
        let mo: &Out = m.outs.iter().find(|o| o.path == MODEL_DST).unwrap();
        let mraw: Vec<u8> = rf.zs.decompress(&mo.z).unwrap();
        let skeys: BM<String, u64> = bfres::keys(&rf.read_zs(SHADER_NAMES).unwrap()).unwrap();
        let ms: Vec<Mat> = bfres::mats(&mraw).unwrap();
        let p_col: &bfres::Param = bfres::find(&ms, "Mt_Body", skeys["p_death_petrified_color"]).unwrap();
        assert_eq!(bfres::read4(&mraw, p_col.at).unwrap(), STONE_PETRIFY_COLOR);
        assert!(m.sizes.iter().all(|(p, _)| p == MODEL_DST || !p.contains(&format!("/{BASE}."))));
        let packed: Vec<Entry> = sarc::parse(&rf.zs.decompress(&m.outs.iter().find(|o| o.path == pack_of(CLASS)).unwrap().z).unwrap()).unwrap();
        for (p, sz) in &m.sizes {
            if let Some(par) = packed.iter().find(|e| e.name == *p).and_then(|e| parent_path(&e.data)) {
                let par_rst: u32 = t.get(&par).unwrap();
                let own_len: u32 = get(&packed, p).unwrap().data.len() as u32;
                assert!(*sz >= par_rst + own_len, "{p}: size {sz} < parent {par} ({par_rst}) + own ({own_len})");
            }
        }
        let ai_sz: u32 = m.sizes.iter().find(|(p, _)| p == AI_DST).unwrap().1;
        assert!(ai_sz >= t.get(AI_FILE).unwrap(), "cloned AI size {ai_sz} < vanilla {}", t.get(AI_FILE).unwrap());
        let o: crate::difficulty::Opts = crate::difficulty::Opts { encounters: true, extra: 100, ..crate::difficulty::Opts::default() };
        let outs: Vec<Out> = crate::difficulty::stage(&mut rf, &o, &none, "seed").unwrap();
        assert!(outs.iter().all(|x| x.path != pack_of(BASE) && x.path != GLOBAL));
        let kept: Byml = Byml::parse(&get(&packed, &sight_file(BASE)).unwrap().data).unwrap();
        let shipped: Byml = Byml::parse(&get(&base(&mut rf), &sight_file(BASE)).unwrap().data).unwrap();
        assert_eq!(kept.root, shipped.root);
    }

    #[test]
    fn the_actor_rows_and_tags_follow_the_ordinary_beamos() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let t: Rst = rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &none, &t).unwrap();
        let info: Byml = Byml::parse(&rf.zs.decompress(&m.outs.iter().find(|o| o.path == ACTOR_INFO).unwrap().z).unwrap()).unwrap();
        let game: Byml = Byml::parse(&rf.zs.decompress(&m.outs.iter().find(|o| o.path == GAME_ACTOR_INFO).unwrap().z).unwrap()).unwrap();
        assert!(rows::find(&info, CLASS).is_some() && rows::find(&game, CLASS).is_some() && rows::find(&info, BASE).is_some());
        let tt: Table = Table::parse(&rf.zs.decompress(&m.outs.iter().find(|o| o.path == TAG).unwrap().z).unwrap()).unwrap();
        assert_eq!(tt.tags_of(CLASS), tt.tags_of(BASE));
    }

    #[test]
    fn the_clone_actor_entry_covers_the_actor_it_is_a_child_of() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let t: Rst = rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &none, &t).unwrap();
        let size = |p: &str| -> u32 { m.sizes.iter().find(|s| s.0 == p).unwrap().1 };
        let child: String = actor_file(CLASS);
        let parent: String = actor_file(BASE);
        assert!(size(&child) >= t.get(&parent).unwrap(), "{} against {}", size(&child), t.get(&parent).unwrap());
    }

    #[test]
    fn feat_extra_card_private_files_get_size_table_entries() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let t: Rst = rsizetable::load(&mut rf).unwrap();
        let ov: Recipe = parse(concat!(
            r#"{"format": 2, "enemy": "Enemy_C_BeamosLongRange", "base": "Enemy_Beamos", "changes": ["#,
            r#"{"op": "behavior", "id": "beam", "card": "shooter_move", "values": {"range": 25.0}}"#,
            r#"]}"#
        ))
        .unwrap();
        let mut layers: Layers = Layers::default();
        layers.multiplayer = true;
        layers.overlays.insert(CLASS.to_string(), ov);
        let m: Made = stage_with(&mut rf, &none, &t, &layers).unwrap();
        let packed: Vec<Entry> = sarc::parse(&rf.zs.decompress(&m.outs.iter().find(|o| o.path == pack_of(CLASS)).unwrap().z).unwrap()).unwrap();
        let extra_own: Vec<&str> = packed
            .iter()
            .filter(|e| e.name.contains(CLASS))
            .map(|e| e.name.as_str())
            .collect();
        assert!(extra_own.len() > 7);
        for p in extra_own {
            assert!(m.sizes.iter().any(|(k, _)| k == p), "missing size entry for {p}");
        }
    }
}
