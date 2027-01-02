use std::path::PathBuf as PB;

use ootrr_game::tex::{repaint, shift};

use crate::byml::{Byml, Node};
use crate::cow_clone::rows::heap;
use crate::custom_enemies::beamos::rename_bfres_str;
use crate::custom_enemies::likelike_sign;
pub use crate::custom_enemies::pack::{actor_file, pack_of, table_file};
use crate::custom_enemies::pack::{self, current};
use crate::difficulty::ambush::{actor, euler, fresh};
use crate::difficulty::battle_bgm as bgm;
use crate::difficulty::stats;
use crate::error::{Error as E, Res};
use crate::fight::apply as fa;
use crate::fight::recipe::{parse, Layers, Recipe};
use crate::flow_locations::dict_id;
use crate::modpack::Pack;
use crate::pickup_pack::rows::{ACTOR_INFO, GAME_ACTOR_INFO};
use crate::pickup_pack::sizes::{file_size, pack_size};
use crate::pickup_pack::tag::{Table, TAG};
use crate::pickup_pack::PACK_DICT;
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst};
use crate::sarc::{self, Entry};
use crate::staging::{Out, MARGIN};
use crate::zs;

pub const BASE: &str = "Enemy_LikeLike";
pub const CLASS: &str = "Enemy_C_LikeLikeStorage";
pub const SEED: &str = "ootrr mega like likes";
pub const SHIELDS: [&str; 3] = ["Weapon_Shield_Mirror", "Weapon_Shield_Hylian", "Weapon_Shield_Deku"];
pub const NEVER: f32 = 1.0e9;
pub const LIFE: i32 = 1;
pub const GRIP_TIMES: f32 = 1.5;
pub const SIZE: f32 = 0.8;
pub const QUIET: &str = "EnemyNoBattleBgm";
pub const LOUD: &str = "EnemyCommon";
pub const FMDB: &str = "Enemy_CLikLike";
pub const MODEL_SRC: &str = "Model/Enemy_LikeLike.Enemy_LikeLike.bfres.zs";
pub const MODEL_DST: &str = "Model/Enemy_LikeLike.Enemy_CLikLike.bfres.zs";
pub const SKIN_SRC: &str = "Tex/Mt_Body_Enemy_LikeLike_Alb.bntx.zs";
pub const SKIN_DST: &str = "Tex/Mt_Body_Enemy_CLikLike_Alb.bntx.zs";
pub const SKIN_OLD: &str = "Mt_Body_Enemy_LikeLike_Alb";
pub const SKIN_NEW: &str = "Mt_Body_Enemy_CLikLike_Alb";
pub const TINT_HUE: f32 = 125.0;
pub const TINT_GAIN: f32 = 0.7;
pub const ATTACK: i32 = 0;
pub const GRAB_DAMAGE: i32 = 0;
pub const ATTACK_BASE: &str = "GameBalance/AttackParam/Enemy_LikeLike.game__gamebalance__AttackParam.bgyml";
pub const HEAP_EXTRA: i32 = 0x4000;
pub const EAT_GRAPH: &str = "AI/Enemy_LikeLike.action.BasicAttack.module.ainb";
pub const DIE_GRAPH: &str = "AI/Enemy_LikeLike.action.die.module.ainb";
pub const UTILITY_GRAPH: &str = "AI/Enemy_LikeLike.utility.root.ainb";
pub const TABLES: [&str; 3] = ["", "LikeLike_HyliaShield", "LikeLike_DekuShield"];
pub const NOTE: &str = "Storage Like Likes: three small green Like Likes that never leave their spot (a copy of the Like Like under its own actor name that does not use the game's own shield steal, has 1 life, a longer grip, four fifths of the usual size, a green skin and no battle music) wait in the Deku Tree meadow of Kokiri Forest, as a child and as an adult. When one swallows you it takes one of your shields, any of them, the Mirror Shield first, then the Hylian Shield, then the Deku Shield: the shield leaves the pouch and your hand. Nothing is written down: the missing shield is the record, read from the game's own flags (a shield you have owned and now have none of). When any Storage Like Like dies it hands back one such shield, the Mirror Shield first. The Mirror Shield goes straight back into the pouch, with the Farore's Wind sparkle rings and orb around the Like Like as the sign. A swallow deals no damage. A wooden sign next to the middle one reads Harmless shield storage (a new line in the sign message file of every language).";
const RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_LikeLikeStorage.json");

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub map: &'static str,
    pub name: &'static str,
    pub at: [f32; 3],
    pub turn: f32,
}

pub const SPOTS: [Spot; 6] = [
    Spot { map: "KokiriForest_Child", name: "child_meadow_south", at: [69.61, 111.85, -13.94], turn: 1.2 },
    Spot { map: "KokiriForest_Child", name: "child_meadow_middle", at: [78.38, 112.71, -5.66], turn: 1.2 },
    Spot { map: "KokiriForest_Child", name: "child_meadow_north", at: [69.68, 111.57, -38.97], turn: 1.2 },
    Spot { map: "KokiriForest_Adult", name: "adult_meadow_west", at: [69.61, 111.94, -13.94], turn: 1.2 },
    Spot { map: "KokiriForest_Adult", name: "adult_meadow_south", at: [78.38, 112.56, -5.66], turn: 1.2 },
    Spot { map: "KokiriForest_Adult", name: "adult_meadow_north", at: [69.68, 111.85, -38.97], turn: 1.2 },
];

pub fn banc(map: &str) -> String {
    format!("Banc/KokiriForest/{map}_Static.bcett.byml.zs")
}

pub fn maps() -> Vec<&'static str> {
    let mut m: Vec<&'static str> = Vec::new();
    for s in SPOTS.iter() {
        if !m.contains(&s.map) {
            m.push(s.map);
        }
    }
    m
}

pub fn life_ref(name: &str) -> String {
    format!("Component/LifeParam/{name}.game__component__LifeParam.bgyml")
}

pub fn life_file(name: &str) -> String {
    format!("Life/LifeParameters/{name}.game__life__LifeParameters.bgyml")
}

pub fn grip_file(name: &str) -> String {
    format!("GameParameter/RestraintParam/{name}.game__enemy__RestraintParam.bgyml")
}

pub fn attack_file(name: &str) -> String {
    format!("GameBalance/AttackParam/{name}.game__gamebalance__AttackParam.bgyml")
}

pub fn model_file(name: &str) -> String {
    format!("Component/ModelInfo/{name}.engine__component__ModelInfo.bgyml")
}

pub fn move_file(name: &str) -> String {
    format!("{}{name}{}", stats::MOVE_DIR, stats::MOVE_EXT)
}

pub fn present_file(name: &str) -> String {
    format!("{}{name}.game__component__BattlePresentationParam.bgyml", bgm::DIR)
}

fn get<'a>(es: &'a [Entry], p: &str) -> Res<&'a Entry> {
    es.iter().find(|e| e.name == p).ok_or_else(|| E::Msg(format!("mega like likes: the {BASE} pack has no {p}, the game files differ")))
}

fn expect(n: &Node, k: &str, want: &str) -> Res<()> {
    let have: &str = n.get(k).and_then(|v| v.as_str()).unwrap_or("");
    if have != want {
        return Err(E::Msg(format!("mega like likes: {k} holds {have} and not {want}, the game files differ")));
    }
    Ok(())
}

pub fn model_info(base: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(base)?;
    expect(&y.root, "FmdbName", BASE)?;
    expect(&y.root, "ModelProjectName", BASE)?;
    y.root.set("FmdbName", Node::Str(FMDB.to_string()));
    if !y.root.set("DebugModelScale", Node::Map(vec![("X".to_string(), Node::F32(SIZE)), ("Y".to_string(), Node::F32(SIZE)), ("Z".to_string(), Node::F32(SIZE))])) {
        return Err(E::Format("mega like likes: the Like Like model info has no map root, the game files differ"));
    }
    y.write()
}

pub fn green(px: [u8; 3]) -> [u8; 3] {
    let [l, a, b]: [f32; 3] = shift::oklab(shift::lin(px));
    let c: f32 = a.hypot(b) * TINT_GAIN;
    let (sin, cos): (f32, f32) = TINT_HUE.to_radians().sin_cos();
    shift::srgb(shift::from_oklab([l, c * cos, c * sin]))
}

pub fn model(raw: &[u8]) -> Res<Vec<u8>> {
    let mut out: Vec<u8> = raw.to_vec();
    rename_bfres_str(&mut out, BASE, FMDB)?;
    rename_bfres_str(&mut out, &format!("{BASE}.{BASE}"), &format!("{BASE}.{FMDB}"))?;
    rename_bfres_str(&mut out, SKIN_OLD, SKIN_NEW)?;
    Ok(out)
}

pub fn skin(raw: &[u8]) -> Res<Vec<u8>> {
    let mut out: Vec<u8> = raw.to_vec();
    rename_bfres_str(&mut out, SKIN_OLD, SKIN_NEW)?;
    let n: repaint::Count = repaint::repaint(&mut out, &green)?;
    if n.changed == 0 || n.skipped * 20 > n.blocks {
        return Err(E::Msg(format!("mega like likes: the skin took {} of {} blocks, {} skipped", n.changed, n.blocks, n.skipped)));
    }
    Ok(out)
}

fn apply_reskin_pack(base: &[Entry], es: &mut Vec<Entry>) -> Res<()> {
    let mi_dst: String = model_file(CLASS);
    es.push(Entry { name: mi_dst.clone(), data: model_info(&get(base, &model_file(BASE))?.data)? });
    let actor_path: String = actor_file(CLASS);
    let actor_e: &mut Entry = es.iter_mut().find(|e| e.name == actor_path).ok_or(E::Format("mega like likes: actor param missing after apply"))?;
    let mut ay: Byml = Byml::parse(&actor_e.data)?;
    let comps: &mut Node = ay.root.get_mut("Components").ok_or(E::Format("mega like likes: actor param has no Components"))?;
    comps.set("ModelInfoRef", Node::Str(format!("?{mi_dst}")));
    actor_e.data = ay.write()?;
    Ok(())
}

fn rows_heap(info: &mut Byml, game: &mut Byml, base_len: usize, len: usize, extra: i32) -> Res<usize> {
    let total: i32 = HEAP_EXTRA.saturating_add(extra);
    pack::rows_by("mega like likes", info, game, BASE, CLASS, |own| heap(own, base_len, len)?.checked_add(total).ok_or(E::Format("mega like likes: the heap size does not fit")), &[("FmdbName", Node::Str(FMDB.to_string()))])
}

pub fn rows(info: &mut Byml, game: &mut Byml, base_len: usize, len: usize) -> Res<usize> {
    rows_heap(info, game, base_len, len, 0)
}

pub fn tags(t: &mut Table) -> Res<()> {
    pack::tags_as("mega like likes", t, BASE, CLASS)
}

pub fn place(y: &mut Byml, s: &Spot, raws: &[&[u8]]) -> Res<u64> {
    let id: u64 = fresh(raws, &format!("{SEED} {} {}", s.map, s.name));
    let mut m: Node = actor(CLASS, id, s.at, euler(0.0, s.turn));
    m.set("Dynamic", Node::Map(vec![("Drop__DropTable".to_string(), Node::Str("None".to_string()))]));
    let acts: &mut Vec<Node> = y.root.get_mut("Actors").and_then(|a| a.as_arr_mut()).ok_or(E::Format("mega like likes: the map has no actor list"))?;
    acts.push(m);
    Ok(id)
}

#[derive(Clone, Debug, Default)]
pub struct Made {
    pub outs: Vec<Out>,
    pub sizes: Vec<(String, u32)>,
    pub grown: Vec<(String, usize, usize)>,
    pub lines: Vec<String>,
    pub records: Vec<fa::StageRecord>,
}

pub fn sources() -> Vec<String> {
    let mut out: Vec<String> = vec![pack_of(BASE), MODEL_SRC.to_string(), SKIN_SRC.to_string()];
    out.extend(likelike_sign::sources());
    out
}

pub fn stage_with(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, layers: &Layers) -> Res<Made> {
    let mut m: Made = Made::default();
    if rf.has(&pack_of(CLASS))? {
        return Err(E::Msg(format!("mega like likes: the game already ships {CLASS}")));
    }
    let bz: Vec<u8> = pack::read_z(rf, have, &pack_of(BASE))?;
    let braw: Vec<u8> = rf.zs.decompress(&bz)?;
    let base: Vec<Entry> = sarc::parse(&braw)?;
    let pid: u32 = dict_id(&bz).unwrap_or(PACK_DICT);
    let r: Recipe = parse(RECIPE).map_err(|e| E::Msg(format!("mega like likes recipe: {e}")))?;
    let r: Recipe = layers.resolve(&r).map_err(|e| E::Msg(e.to_string()))?;
    let mut ap: fa::Applied = fa::apply_with_cards(&base, &r, rf, have, layers.cards.as_ref()).map_err(|f| E::Msg(f.to_string()))?;
    m.outs.extend(crate::difficulty::fx::bone_stage(rf, have, &ap.elink_adds)?);
    apply_reskin_pack(&base, &mut ap.entries)?;
    let raw: Vec<u8> = sarc::write(&ap.entries)?;
    let mut near: Vec<(String, usize)> = base.iter().map(|e| (e.name.clone(), e.data.len())).collect();
    near.extend(ap.peers.iter().cloned());
    let mut own_paths: Vec<String> = ap.own.clone();
    own_paths.push(model_file(CLASS));
    own_paths.push(actor_file(CLASS));
    for p in &own_paths {
        let len: usize = get(&ap.entries, p)?.data.len();
        let learned: u32 = file_size(rst, &near, p, len)?;
        let sz: u32 = if *p == actor_file(CLASS) {
            learned.max(rst.get(&actor_file(BASE)).map_or(0, |s| s.saturating_add(rsizetable::align(len as u64) as u32)))
        } else {
            learned
        };
        m.sizes.push((p.clone(), sz));
    }
    m.sizes.push((pack_of(CLASS), pack_size(raw.len())?));
    m.outs.push(Out { path: pack_of(CLASS), z: zs::compress_raw(&raw, Some(pid))?, old: 0, new: raw.len() });
    for (src, dst, edit) in [(MODEL_SRC, MODEL_DST, model as fn(&[u8]) -> Res<Vec<u8>>), (SKIN_SRC, SKIN_DST, skin)] {
        let z: Vec<u8> = pack::read_z(rf, have, src)?;
        let new: Vec<u8> = edit(&rf.zs.decompress(&z)?)?;
        let sz: u32 = rst.get(src).ok_or_else(|| E::Msg(format!("mega like likes: {src} has no size table entry")))?;
        m.sizes.push((dst.to_string(), sz));
        m.outs.push(Out { path: dst.to_string(), z: zs::compress_raw(&new, dict_id(&z))?, old: 0, new: new.len() });
    }
    let (iraw, iid): (Vec<u8>, u32) = current(rf, have, ACTOR_INFO)?;
    let (graw, gid): (Vec<u8>, u32) = current(rf, have, GAME_ACTOR_INFO)?;
    let mut info: Byml = Byml::parse(&iraw)?;
    let mut game: Byml = Byml::parse(&graw)?;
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
    for (p, y, old, id) in [(ACTOR_INFO, &info, iraw.len(), iid), (GAME_ACTOR_INFO, &game, graw.len(), gid)] {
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
    for map in maps() {
        let file: String = banc(map);
        let (mraw, mid): (Vec<u8>, u32) = current(rf, have, &file)?;
        let dynamic: String = file.replace("_Static.", "_Dynamic.");
        let land: Vec<u8> = current(rf, have, &dynamic).map(|x| x.0).unwrap_or_default();
        let mut y: Byml = Byml::parse(&mraw)?;
        let mut n: usize = 0;
        for s in SPOTS.iter().filter(|s| s.map == map) {
            place(&mut y, s, &[&mraw, &land])?;
            n += 1;
        }
        let mut signs: usize = 0;
        for p in likelike_sign::POSTS.iter().filter(|p| p.map == map) {
            likelike_sign::place(&mut y, p, &[&mraw, &land])?;
            signs += 1;
        }
        let mout: Vec<u8> = y.write()?;
        m.outs.push(Out { path: file.clone(), z: zs::compress_raw(&mout, Some(mid))?, old: mraw.len(), new: mout.len() });
        m.lines.push(format!("{file}: {n} {CLASS} placed, {signs} {} placed", likelike_sign::SIGN));
    }
    m.outs.extend(likelike_sign::stage(rf, have)?);
    m.lines.push(format!("{CLASS}: new actor class, pack {} bytes with {} files ({} of its own)", raw.len(), ap.entries.len(), own_paths.len()));
    Ok(m)
}

pub fn sized(rf: &mut Romfs, t: &mut Rst, m: &Made) -> Res<usize> {
    let mut n: usize = 0;
    for (p, sz) in &m.sizes {
        t.set_size(p, *sz)?;
        n += 1;
    }
    for (p, old, new) in &m.grown {
        if new > old && t.grow(p, *old as u64, *new as u64, MARGIN)?.is_some() {
            n += 1;
        }
    }
    for o in m.outs.iter().filter(|o| !m.sizes.iter().any(|s| s.0 == o.path)) {
        n += crate::staging::grow_out(rf, t, o)?;
    }
    Ok(n)
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst) -> Res<Made> {
    stage_with(rf, have, rst, &Layers::default())
}

pub fn write_with(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>, layers: &Layers) -> Res<(usize, Vec<String>, Vec<fa::StageRecord>)> {
    let root: PB = pk.work.join("romfs");
    if rst.is_none() {
        *rst = Some(rsizetable::load(rf)?);
    }
    let t: &mut Rst = rst.as_mut().ok_or(E::Format("mega like likes: no size table"))?;
    let m: Made = crate::staging::with_staged(&root, |have| stage_with(rf, have, t, layers))?;
    for o in &m.outs {
        pk.write_romfs(&o.path, &o.z)?;
    }
    sized(rf, t, &m)?;
    Ok((m.outs.len(), m.lines, m.records))
}

pub fn write(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>) -> Res<(usize, Vec<String>)> {
    let (n, lines, _): (usize, Vec<String>, Vec<fa::StageRecord>) = write_with(rf, pk, rst, &Layers::default())?;
    Ok((n, lines))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::{audit, Ainb};

    const COUNT: &str = "QueryGetPouchContentNumByActorName";
    const POUCH: &str = "OneShotAddOrRemovePouchContent";
    const GET_BOOL: &str = "QueryGetGameDataBool";
    const GET_STRUCT: &str = "QueryGetNonStructGameDataStruct";
    const SET_TEXT: &str = "ExecuteBlackboardSetString";

    fn root() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::path();
        if p.join("Pack/Actor").is_dir() { Some(p) } else { None }
    }

    fn base() -> Option<(Romfs, Vec<Entry>)> {
        let mut rf: Romfs = Romfs::open(&root()?).unwrap();
        let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pack_of(BASE)).unwrap()).unwrap();
        Some((rf, es))
    }

    fn built() -> Option<(Romfs, Vec<Entry>, Vec<Entry>)> {
        let (mut rf, b): (Romfs, Vec<Entry>) = base()?;
        let r: Recipe = parse(RECIPE).unwrap();
        let mut ap: fa::Applied = fa::apply(&b, &r, &mut rf).unwrap();
        apply_reskin_pack(&b, &mut ap.entries).unwrap();
        Some((rf, b, ap.entries))
    }

    #[test]
    fn the_clone_adds_own_files_and_clones_three_graphs() {
        let Some((_, b, es)) = built() else { return };
        for e in &b {
            assert_eq!(sarc::get(&es, &e.name).unwrap().data, e.data, "mutated {}", e.name);
        }
        for p in [actor_file(CLASS), table_file(CLASS), life_ref(CLASS), life_file(CLASS), grip_file(CLASS), attack_file(CLASS), model_file(CLASS), move_file(CLASS), present_file(CLASS)] {
            assert!(sarc::get(&es, &p).is_some(), "{p}");
        }
        let ap: Byml = Byml::parse(&sarc::get(&es, &actor_file(CLASS)).unwrap().data).unwrap();
        assert_eq!(ap.root.get("Components").and_then(|c| c.get("ModelInfoRef")).and_then(|v| v.as_str()), Some(format!("?{}", model_file(CLASS)).as_str()));
        let mi: Byml = Byml::parse(&sarc::get(&es, &model_file(CLASS)).unwrap().data).unwrap();
        let sc: &Node = mi.root.get("DebugModelScale").unwrap();
        for k in ["X", "Y", "Z"] {
            assert_eq!(sc.get(k), Some(&Node::F32(SIZE)), "{k}");
        }
        let y: Byml = Byml::parse(&sarc::get(&es, &life_file(CLASS)).unwrap().data).unwrap();
        let v: Byml = Byml::parse(&sarc::get(&b, &life_file(BASE)).unwrap().data).unwrap();
        let (Some(Node::I32(a)), Some(Node::I32(c))) = (y.root.get("MaxLife"), v.root.get("MaxLife")) else { panic!() };
        assert_eq!(*a, 1);
        assert!(*c > 1, "the ordinary Like Like has {c}");
        let at: Byml = Byml::parse(&sarc::get(&es, &attack_file(CLASS)).unwrap().data).unwrap();
        assert_eq!(at.root.get("BaseAttackPower"), Some(&Node::I32(ATTACK)));
        for a in at.root.get("AttackParams").unwrap().as_arr().unwrap() {
            assert_eq!(a.get("DamageMultiplier"), Some(&Node::F32(0.0)));
        }
        let g: Byml = Byml::parse(&sarc::get(&es, &grip_file(CLASS)).unwrap().data).unwrap();
        assert_eq!(g.root.get(crate::difficulty::hurt::GRAB_KEY), Some(&Node::I32(GRAB_DAMAGE)));
        assert_eq!(crate::difficulty::hurt::grab(&sarc::get(&es, &grip_file(CLASS)).unwrap().data, crate::difficulty::hurt::Hurt::OneHit).unwrap(), None);
        assert_eq!(crate::difficulty::hurt::grab_scaled(&sarc::get(&es, &grip_file(CLASS)).unwrap().data, crate::difficulty::hurt::Hurt::OneHit, 300).unwrap(), None);
        let plain_grip: Byml = Byml::parse(&sarc::get(&es, &grip_file(BASE)).unwrap().data).unwrap();
        assert_eq!(plain_grip.root.get(crate::difficulty::hurt::GRAB_KEY), None);
        let plain: Byml = Byml::parse(&sarc::get(&es, ATTACK_BASE).unwrap().data).unwrap();
        assert_eq!(plain.root.get("BaseAttackPower"), Some(&Node::I32(2)));
        assert_eq!(crate::difficulty::stats::attack(&sarc::get(&es, &attack_file(CLASS)).unwrap().data, 1000).unwrap(), None);
        let t: Byml = Byml::parse(&sarc::get(&es, &table_file(CLASS)).unwrap().data).unwrap();
        assert_eq!(t.root.get("Components").and_then(|c| c.get("RestraintParam")).and_then(|v| v.as_str()), Some(format!("?{}", grip_file(CLASS)).as_str()));
        assert_eq!(t.root.get("Components").and_then(|c| c.get("MovementParam")).and_then(|v| v.as_str()), Some(format!("?{}", move_file(CLASS)).as_str()));
        assert_eq!(mi.root.get("FmdbName").and_then(|v| v.as_str()), Some(FMDB));
        assert_eq!(mi.root.get("ModelProjectName").and_then(|v| v.as_str()), Some(BASE));
    }

    #[test]
    fn the_clone_cannot_walk_but_still_turns_and_the_plain_like_like_keeps_its_speed() {
        let Some((_, _, es)) = built() else { return };
        let own: Byml = Byml::parse(&sarc::get(&es, &move_file(CLASS)).unwrap().data).unwrap();
        let plain: Byml = Byml::parse(&sarc::get(&es, &move_file(BASE)).unwrap().data).unwrap();
        let speed = |y: &Byml, k: &str| -> f32 { match y.root.get(k) { Some(Node::F32(v)) => *v, _ => panic!("{k}") } };
        for k in ["WalkSpeed", "JogSpeed", "RunSpeed", "DashSpeed", "EscapeSpeed", "StrafeSpeed", "WalkBackwardsSpeed", "SpecialMoveSpeed"] {
            assert_eq!(speed(&own, k), 0.0, "{k}");
            assert_ne!(speed(&plain, k), 0.0, "{k}");
        }
        for k in ["WalkRotateSpeed", "RotateSpeed"] {
            assert_eq!(speed(&own, k), speed(&plain, k), "{k}");
        }
    }

    #[test]
    fn green_keeps_the_lightness_and_turns_every_colour_to_one_hue() {
        for px in [[180, 150, 90], [90, 60, 40], [170, 40, 40], [220, 160, 40]] {
            let (was, now): ([f32; 3], [f32; 3]) = (shift::oklab(shift::lin(px)), shift::oklab(shift::lin(green(px))));
            assert!((was[0] - now[0]).abs() < 0.03, "{px:?}");
            let hue: f32 = now[2].atan2(now[1]).to_degrees().rem_euclid(360.0);
            assert!((hue - TINT_HUE).abs() < 12.0, "{px:?} {hue}");
            assert!(now[1].hypot(now[2]) < 0.16, "{px:?} is too bright a green");
        }
        let grey: [f32; 3] = shift::oklab(shift::lin(green([200, 200, 200])));
        assert!(grey[1].hypot(grey[2]) < 0.02, "{grey:?}");
    }

    #[test]
    fn the_model_and_skin_are_copies_under_their_own_names() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let has = |b: &[u8], n: &str| -> bool { b.windows(n.len()).any(|w| w == n.as_bytes()) };
        let old: Vec<u8> = rf.read_zs(MODEL_SRC).unwrap();
        let new: Vec<u8> = model(&old).unwrap();
        assert_eq!(new.len(), old.len());
        assert!(has(&new, SKIN_NEW) && !has(&new, SKIN_OLD));
        let old: Vec<u8> = rf.read_zs(SKIN_SRC).unwrap();
        let new: Vec<u8> = skin(&old).unwrap();
        assert_eq!(new.len(), old.len());
        assert!(has(&new, SKIN_NEW) && !has(&new, SKIN_OLD));
        let ts: Vec<ootrr_game::tex::bntx::Tex> = ootrr_game::tex::bntx::parse(&new).unwrap();
        let im: ootrr_game::tex::image::Img = ootrr_game::tex::surface::decode(&new, &ts[0]).unwrap();
        let (mut coloured, mut green_ones): (usize, usize) = (0, 0);
        for p in im.px.chunks_exact(4).step_by(11) {
            let [_, a, b]: [f32; 3] = shift::oklab(shift::lin([p[0], p[1], p[2]]));
            if a.hypot(b) > 0.03 {
                coloured += 1;
                let hue: f32 = b.atan2(a).to_degrees().rem_euclid(360.0);
                if (hue - TINT_HUE).abs() < 20.0 && a.hypot(b) < 0.16 {
                    green_ones += 1;
                }
            }
        }
        assert!(coloured > 1000 && green_ones * 10 >= coloured * 9, "{green_ones} of {coloured} coloured texels are a quiet green");
        assert!(!rf.has(MODEL_DST).unwrap() && !rf.has(SKIN_DST).unwrap());
    }

    #[test]
    fn the_copy_is_four_fifths_of_the_size_of_a_plain_like_like() {
        assert_eq!(SIZE, 0.8);
        let Some((_, b)) = base() else { return };
        let plain: Byml = Byml::parse(&sarc::get(&b, &model_file(BASE)).unwrap().data).unwrap();
        let own: Byml = Byml::parse(&model_info(&sarc::get(&b, &model_file(BASE)).unwrap().data).unwrap()).unwrap();
        for k in ["X", "Y", "Z"] {
            assert_eq!(plain.root.get("DebugModelScale").and_then(|s| s.get(k)), Some(&Node::F32(1.0)), "{k}");
            assert_eq!(own.root.get("DebugModelScale").and_then(|s| s.get(k)), Some(&Node::F32(0.8)), "{k}");
        }
    }

    #[test]
    fn the_copy_has_a_quiet_presentation_of_its_own_and_plain_like_likes_keep_their_music() {
        let Some((_, _, es)) = built() else { return };
        let link = |name: &str| -> String {
            let y: Byml = Byml::parse(&sarc::get(&es, &actor_file(name)).unwrap().data).unwrap();
            y.root.get("Components").and_then(|c| c.get(bgm::REF)).and_then(|v| v.as_str()).unwrap().trim_start_matches('?').to_string()
        };
        assert_eq!(link(BASE), present_file(LOUD));
        assert_eq!(link(CLASS), present_file(CLASS));
        assert!(!bgm::silent(&es, &present_file(LOUD), 0).unwrap());
        assert!(bgm::silent(&es, &present_file(CLASS), 0).unwrap());
        let loud: Byml = Byml::parse(&sarc::get(&es, &present_file(LOUD)).unwrap().data).unwrap();
        assert_eq!(loud.root.get(bgm::BGM).and_then(|v| v.as_str()), Some(bgm::THEME));
        let own: Byml = Byml::parse(&sarc::get(&es, &present_file(CLASS)).unwrap().data).unwrap();
        assert!(own.root.get(bgm::BGM).is_none() && own.root.get(bgm::PARENT).is_none());
        assert_eq!(bgm::linked(&es).unwrap(), vec![present_file(LOUD), present_file(CLASS)]);
    }

    #[test]
    fn no_backup_pushes_backup_timer_past_any_fight() {
        let Some((_, b)) = base() else { return };
        let old: Vec<u8> = sarc::get(&b, UTILITY_GRAPH).unwrap().data.clone();
        let mut a: Ainb = Ainb::parse(&old).unwrap();
        assert_eq!(fa::behaviors::patch_storage_no_backup(&mut a, NEVER).unwrap(), 0);
        let patched: Vec<u8> = crate::difficulty::hook::patch_graph(&old, &crate::difficulty::backup::HOOK).unwrap().unwrap();
        let mut got: Ainb = Ainb::parse(&patched).unwrap();
        fa::behaviors::patch_storage_quiet(&mut got, NEVER).unwrap();
        let timers: Vec<f32> = got.find_els(crate::difficulty::backup::TIMER).iter().filter_map(|&i| got.prop_f32(i, "CountFrames")).collect();
        assert_eq!(timers, vec![NEVER]);
        assert!(audit(&got).is_empty());
    }

    #[test]
    fn staging_covers_the_parent_actor_size_and_the_note_drops_experimental() {
        assert!(NOTE.contains("four fifths of the usual size") && NOTE.contains("1 life") && NOTE.contains("green") && NOTE.contains("no battle music") && NOTE.contains("Harmless shield storage"));
        assert!(!NOTE.contains("Experimental") && !NOTE.contains("tougher") && !NOTE.contains("violet") && !NOTE.contains("three times"));
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let rst: Rst = rsizetable::load(&mut rf).unwrap();
        let none = |_p: &str| -> Option<Vec<u8>> { None };
        let m: Made = stage(&mut rf, &none, &rst).unwrap();
        let pk: Vec<Entry> = sarc::parse(&rf.zs.decompress(&m.outs[0].z).unwrap()).unwrap();
        let len: usize = sarc::get(&pk, &actor_file(CLASS)).unwrap().data.len();
        let floor: u32 = rst.get(&actor_file(BASE)).unwrap().saturating_add(rsizetable::align(len as u64) as u32);
        let got: u32 = m.sizes.iter().find(|(p, _)| *p == actor_file(CLASS)).unwrap().1;
        assert!(got >= floor, "{got} < {floor}");
    }

    #[test]
    fn the_tooltip_says_small_green_and_one_hit_and_the_setting_stays_on_the_cosmetics_page() {
        let t: &str = crate::settings::schema().get(crate::difficulty::MEGA_LIKE).unwrap().tip.as_str();
        assert!(t.contains("Small green") && t.contains("one hit"), "{t}");
        assert!(!t.contains("tougher") && !t.contains("Friendly") && !t.contains(';'), "{t}");
        assert!(crate::settings::menu::MENU.iter().any(|p| p.id == "cosmetics" && p.sections.iter().any(|s| s.ids.contains(&crate::difficulty::MEGA_LIKE))));
    }

    #[test]
    fn the_eating_graph_takes_a_shield_before_the_vanilla_enter_step_and_reads_back() {
        let Some((_, _, es)) = built() else { return };
        let eat_e: &Entry = es.iter().find(|e| e.name.ends_with(".action.BasicAttack.module.ainb") && e.name != EAT_GRAPH).unwrap();
        let a: Ainb = Ainb::parse(&eat_e.data).unwrap();
        assert_eq!(a.find_els(POUCH).len(), 3);
        assert_eq!(a.find_els(COUNT).len(), 3);
        assert!(audit(&a).is_empty());
    }

    #[test]
    fn the_death_graph_gives_back_the_mirror_shield_first_and_reads_back() {
        let Some((_, _, es)) = built() else { return };
        let die_e: &Entry = es.iter().find(|e| e.name.ends_with(".action.die.module.ainb") && e.name != DIE_GRAPH).unwrap();
        let a: Ainb = Ainb::parse(&die_e.data).unwrap();
        assert_eq!(a.find_els(POUCH).len(), 1);
        assert_eq!(a.find_els(SET_TEXT).len(), 2);
        assert_eq!(a.find_els(GET_BOOL).len(), 3);
        let flags: Vec<String> = a.find_els(GET_BOOL).iter().map(|&i| a.in_str(i, "GameDataName").unwrap_or("").to_string()).collect();
        assert!(flags.contains(&"Weapon_Shield_Mirror".to_string()));
        assert_eq!(a.find_els(GET_STRUCT).len(), 3);
        assert!(audit(&a).is_empty());
        let root: usize = a.find_els("OneShotDropReserveDropItemCreate")[0];
        assert!(a.parent_of(root).is_ok());
    }

    #[test]
    fn six_spots_lie_in_the_two_forest_maps() {
        assert_eq!(SPOTS.len(), 6);
        assert_eq!(maps(), vec!["KokiriForest_Child", "KokiriForest_Adult"]);
        assert_eq!(SPOTS.iter().filter(|s| s.map == "KokiriForest_Child").count(), 3);
    }

    #[test]
    fn a_spot_adds_one_actor_without_scale() {
        let mut y: Byml = Byml { root: Node::Map(vec![("Actors".to_string(), Node::Arr(vec![]))]), version: 7, big: false };
        place(&mut y, &SPOTS[0], &[]).unwrap();
        let acts: &[Node] = y.root.get("Actors").unwrap().as_arr().unwrap();
        assert_eq!(acts.len(), 1);
        assert_eq!(acts[0].get("Gyaml").and_then(|v| v.as_str()), Some(CLASS));
        assert_eq!(acts[0].get("Scale"), None);
    }

    #[test]
    fn every_spot_stands_on_the_navmesh() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        for m in maps() {
            let g: crate::difficulty::ground::Ground = crate::difficulty::ground::load(&mut rf, m).unwrap().unwrap();
            for s in SPOTS.iter().filter(|s| s.map == m) {
                let f: Option<(f32, u32)> = g.floor_near(s.at[0], s.at[1], s.at[2], 0.5, 0.5);
                assert!(f.is_some(), "{} is not on the floor of {m}", s.name);
                assert!(g.clear(s.at) > 0.5, "{} is inside a wall of {m}", s.name);
            }
        }
    }
}
