use crate::byml::{Byml, Node};
use crate::error::{Error as E, Res};
use crate::pickup_pack::actor::{add_spin, ANIM_REF, AS_INFO_REF, AUTO_PLAY, SPIN};
use crate::pickup_pack::closure::{actor_file, chain, local, norm, Chain, Pool, COMPONENTS};
use crate::pickup_pack::kit::inherited;
use crate::pickup_pack::model::anim_file;
use crate::pickup_pack::sizes;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::sarc::{self, Entry};
use crate::soul_model::{f32_at, pose_file, put_f32, rd, root_bases, swap_anims, u32_at, ANIM_LIST, COMMON_ANIM};
use crate::zs;

pub(crate) const COLD_ANIM: &str = "OOTRR_Item_Cold_Animation";
const BONE_FLAGS: usize = 0x28;
const BONE_CURVES: usize = 0x08;
const BONE_COUNT: usize = 0x2E;
const CURVE_KEYS: usize = 0x08;
const CURVE_KIND: usize = 0x10;
const CURVE_TARGET: usize = 0x14;
const CURVE_SCALE: usize = 0x24;
const CURVE_OFFSET: usize = 0x28;
const KIND_MASK: u32 = 0x7F;
const CUBIC_BYTES: u32 = 0x0A;
const TURN_Y: u32 = 0x24;

pub(crate) fn reversed(raw: &[u8]) -> Res<Vec<u8>> {
    let bone: usize = root_bases(raw)?.into_iter().find(|b| b.0 == SPIN).map(|b| b.2 - BONE_FLAGS).ok_or_else(|| E::Msg(format!("ice trap spin: the item animation has no {SPIN}")))?;
    if raw.get(bone + BONE_COUNT) != Some(&1) {
        return Err(E::Msg(format!("ice trap spin: {SPIN} does not move the Root bone with one curve, the game files differ")));
    }
    let c: usize = rd(raw, bone + BONE_CURVES)? as usize;
    if u32_at(raw, c + CURVE_KIND)? & KIND_MASK != CUBIC_BYTES || u32_at(raw, c + CURVE_TARGET)? != TURN_Y || f32_at(raw, c + CURVE_OFFSET)? != 0.0 {
        return Err(E::Msg(format!("ice trap spin: the curve of {SPIN} is not a plain turn, the game files differ")));
    }
    let keys: usize = rd(raw, c + CURVE_KEYS)? as usize;
    let mut out: Vec<u8> = raw.to_vec();
    for at in [c + CURVE_SCALE, keys, keys + 4] {
        let v: f32 = f32_at(raw, at)?;
        if !(v > 0.0) {
            return Err(E::Msg(format!("ice trap spin: {SPIN} does not turn forward, the game files differ")));
        }
        put_f32(&mut out, at, -v)?;
    }
    Ok(out)
}

pub(crate) fn model(rf: &mut Romfs, rst: &mut Rst) -> Res<(String, Vec<u8>)> {
    let from: String = pose_file(COMMON_ANIM);
    let to: String = pose_file(COLD_ANIM);
    let z: Vec<u8> = rf.read(&from)?;
    let n: u32 = rst.get(&from).ok_or_else(|| E::Msg(format!("ice trap spin: the size table has no entry for {from}")))?;
    rst.set_size(&to, n)?;
    Ok((to, zs::compress_raw(&reversed(&rf.zs.decompress(&z)?)?, zs::dict_of(&z))?))
}

pub(crate) fn list(n: &mut Node, who: &str) -> Res<()> {
    let l: &mut Vec<Node> = n.get_mut(ANIM_LIST).and_then(Node::as_arr_mut).ok_or_else(|| E::Msg(format!("ice trap spin: {who} has no animation list")))?;
    swap_anims(l, COLD_ANIM, &[])
}

pub(crate) fn pack(raw: &[u8], name: &str) -> Res<Vec<u8>> {
    let mut es: Vec<Entry> = sarc::parse(raw)?;
    let mut p: Pool = Pool::default();
    p.add_pack(&es)?;
    let c: Chain = chain(&p, name)?;
    let file = |k: &str| -> Res<String> { c.comps.get(k).and_then(|v| norm(v)).ok_or_else(|| E::Msg(format!("ice trap spin: {name} has no {k}"))) };
    let from: String = file(ANIM_REF)?;
    let mut anim: Byml = p.byml(&from)?;
    let shown: Node = inherited(&p, &from, ANIM_LIST)?.ok_or_else(|| E::Msg(format!("ice trap spin: {from} lists no animation")))?;
    anim.root.set(ANIM_LIST, shown);
    list(&mut anim.root, name)?;
    let mut fresh: Vec<(String, Vec<u8>)> = vec![(anim_file(name), anim.write()?)];
    let mut actor: Byml = p.byml(&actor_file(name))?;
    let version: u16 = actor.version;
    let comps: &mut Node = actor.root.get_mut(COMPONENTS).ok_or_else(|| E::Msg(format!("ice trap spin: {name} has no component list")))?;
    comps.set(ANIM_REF, Node::Str(local(&anim_file(name))));
    if inherited(&p, &file(AS_INFO_REF)?, AUTO_PLAY)?.as_ref().and_then(|v| v.as_str()) != Some(SPIN) {
        add_spin(&p, name, version, comps, &mut fresh)?;
    }
    fresh.push((actor_file(name), actor.write()?));
    for (f, d) in fresh {
        sarc::set(&mut es, &f, d);
    }
    sarc::write(&es)
}

pub(crate) fn fit(rst: &mut Rst, was: &[u8], now: &[u8]) -> Res<()> {
    let old: Vec<Entry> = sarc::parse(was)?;
    let peers: Vec<(String, usize)> = old.iter().map(|e| (e.name.clone(), e.data.len())).collect();
    for e in sarc::parse(now)? {
        if sarc::get(&old, &e.name).is_none_or(|o| o.data.len() < e.data.len()) {
            let n: u32 = sizes::file_size(rst, &peers, &e.name, e.data.len())?;
            rst.set_size(&e.name, n)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf as PB;

    use super::*;
    use crate::soul_model::PROJECT_ROW;

    fn anims(names: &[&str]) -> Node {
        let rows: Vec<Node> = names.iter().map(|n| Node::Map(vec![(PROJECT_ROW.to_string(), Node::Str(n.to_string()))])).collect();
        Node::Map(vec![(ANIM_LIST.to_string(), Node::Arr(rows))])
    }

    #[test]
    fn feat_cold_animation_flips_only_rotate_obj_y_curve() {
        let p: PB = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return;
        }
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        let raw: Vec<u8> = rf.read_zs(&pose_file(COMMON_ANIM)).unwrap();
        let out: Vec<u8> = reversed(&raw).unwrap();
        assert_eq!(out.len(), raw.len());
        let bone: usize = root_bases(&raw).unwrap().into_iter().find(|b| b.0 == SPIN).unwrap().2 - BONE_FLAGS;
        let c: usize = rd(&raw, bone + BONE_CURVES).unwrap() as usize;
        let keys: usize = rd(&raw, c + CURVE_KEYS).unwrap() as usize;
        let mut want: Vec<u8> = raw.clone();
        for (at, v) in [(c + CURVE_SCALE, std::f32::consts::TAU / 255.0), (keys, 1.0 / 255.0), (keys + 4, std::f32::consts::TAU / 150.0)] {
            let was: f32 = f32_at(&raw, at).unwrap();
            assert!((was - v).abs() < 1e-6, "{at:#x} holds {was} and not {v}");
            want[at..at + 4].copy_from_slice(&(-was).to_le_bytes());
        }
        assert!(out == want, "more than the three turn values of {SPIN} changed");
        assert_eq!(raw.iter().zip(&out).filter(|(a, b)| a != b).count(), 3);

        let edit = |at: usize, v: &[u8]| -> Vec<u8> {
            let mut b: Vec<u8> = raw.clone();
            b[at..at + v.len()].copy_from_slice(v);
            b
        };
        let name: usize = raw.windows(SPIN.len()).position(|w| w == SPIN.as_bytes()).unwrap();
        let bad: [(&str, Vec<u8>); 9] = [
            ("reversed twice", out.clone()),
            ("not a model file", edit(0, b"NOPE")),
            ("no such clip", edit(name, b"Rotate_Obx")),
            ("two curves", edit(bone + BONE_COUNT, &[2])),
            ("another curve kind", edit(c + CURVE_KIND, &[0x1A])),
            ("another axis", edit(c + CURVE_TARGET, &[0x20])),
            ("a start angle", edit(c + CURVE_OFFSET, &1.0f32.to_le_bytes())),
            ("keys outside the file", edit(c + CURVE_KEYS, &(raw.len() as u64).to_le_bytes())),
            ("cut short", raw[..c + CURVE_SCALE].to_vec()),
        ];
        for (why, b) in bad {
            assert!(reversed(&b).is_err(), "{why} is accepted");
        }
    }

    #[test]
    fn feat_a_backward_pickup_keeps_its_pose_and_needs_the_shared_spin() {
        let mut n: Node = anims(&[COMMON_ANIM, "Item_Ocarina_Time_Animation"]);
        list(&mut n, "Obj_X").unwrap();
        assert_eq!(n, anims(&[COLD_ANIM, "Item_Ocarina_Time_Animation"]));
        assert!(list(&mut n, "Obj_X").is_err());
        assert!(list(&mut Node::Map(Vec::new()), "Obj_X").is_err());
    }

    #[test]
    fn feat_every_new_or_grown_file_in_a_backward_pickup_fits_its_size_entry() {
        let (kept, grown, new): (String, String, String) = (anim_file("Kept"), anim_file("Grown"), anim_file("New"));
        let file = |n: &String, len: usize| Entry { name: n.clone(), data: vec![0; len] };
        let was: Vec<u8> = sarc::write(&[file(&kept, 64), file(&grown, 64)]).unwrap();
        let now: Vec<u8> = sarc::write(&[file(&kept, 64), file(&grown, 4096), file(&new, 128)]).unwrap();
        let mut rst: Rst = Rst { version: 1, name_len: 160, crc: Vec::new(), names: Vec::new() };
        rst.set_size(&kept, 564).unwrap();
        rst.set_size(&grown, 664).unwrap();
        fit(&mut rst, &was, &now).unwrap();
        assert_eq!(rst.get(&kept), Some(564));
        assert!(rst.get(&grown).is_some_and(|n| n >= 4096 + 600), "{:?}", rst.get(&grown));
        assert!(rst.get(&new).is_some_and(|n| n >= 128 + 600), "{:?}", rst.get(&new));
    }
}
