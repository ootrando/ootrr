use std::collections::BTreeMap as BM;

use crate::custom_enemies::beamos::rename_bfres_str;
use crate::custom_enemies::pack::Made;
use crate::enemy_health_bars::look::{bad, paint_strip, rename, source, PROJECT};
use crate::error::Res;
use crate::fres::merge::check;
use crate::key_colors::look::model_file;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::song_models::tex_file;
use crate::staging::Out;
use crate::tex::bntx::{self, Tex};
use crate::tex::repaint::{repaint, Count};
use crate::tex::surface::{self, Kind};
use crate::zs;

pub type Shade = fn([u8; 3]) -> [u8; 3];

pub const FMDB: &str = "Obj_Ootrr_HpDark";
pub const MODEL: &str = "Component/ModelInfo/Obj_Ootrr_HpDark.engine__component__ModelInfo.bgyml";
pub const CHARCOAL: [f32; 3] = [0.16, 0.145, 0.145];
pub const SHADES: [Shade; 2] = [charcoal, black];
pub const TEXTURES: [(&str, &str); 2] = [("Mt_Obj_Heart_Alb", "Mt_Obj_HpDrk_Alb"), ("Mt_Obj_Heart_Emm", "Mt_Obj_HpDrk_Emm")];
pub const MATERIAL: (&str, &str) = ("Mt_Obj_Heart", "Mt_Obj_HpDrk");
pub const SHAPE: (&str, &str) = ("BodyMesh_low1__Mt_Obj_Heart", "BodyMesh_low1__Mt_Obj_HpDrk");

pub fn file() -> String {
    model_file(PROJECT, FMDB)
}

pub fn sources() -> Vec<String> {
    let mut v: Vec<String> = vec![source()];
    v.extend(TEXTURES.iter().map(|(old, _)| tex_file(old)));
    v
}

pub fn charcoal(px: [u8; 3]) -> [u8; 3] {
    let [r, g, b]: [f32; 3] = px.map(f32::from);
    let luma: f32 = 0.299 * r + 0.587 * g + 0.114 * b;
    CHARCOAL.map(|k| (luma * k).round() as u8)
}

pub fn black(_: [u8; 3]) -> [u8; 3] {
    [0; 3]
}

fn padding(b: &[u8], name: &str) -> Res<usize> {
    let ts: Vec<Tex> = bntx::parse(b)?;
    let t: &Tex = bntx::find(&ts, name).ok_or_else(|| bad(&format!("the file of {name} holds no texture of that name")))?;
    let k: Kind = surface::kind(t.fmt).ok_or_else(|| bad(&format!("{name} has a format that cannot be darkened")))?;
    let data: &[u8] = b.get(t.off..t.off + t.size).ok_or_else(|| bad(&format!("the data of {name} leaves the file")))?;
    Ok(data.chunks_exact(k.bytes()).filter(|c| c.iter().all(|x| *x == 0)).count())
}

pub fn texture(raw: &[u8], old: &str, new: &str, shade: Shade) -> Res<Vec<u8>> {
    let empty: usize = padding(raw, old)?;
    let mut b: Vec<u8> = raw.to_vec();
    let n: Count = repaint(&mut b, &shade)?;
    if n.changed == 0 || n.skipped != empty {
        return Err(bad(&format!("{old} could not be darkened, {} of {} blocks were skipped and {empty} are empty", n.skipped, n.blocks)));
    }
    rename_bfres_str(&mut b, old, new)?;
    Ok(b)
}

fn dress(heart: &[u8]) -> Res<Vec<u8>> {
    let mut b: Vec<u8> = heart.to_vec();
    for (old, new) in TEXTURES {
        rename_bfres_str(&mut b, old, new)?;
    }
    Ok(b)
}

pub fn model(heart: &[u8], keys: &BM<String, u64>) -> Res<Vec<u8>> {
    let mut b: Vec<u8> = dress(heart)?;
    paint_strip(&mut b, keys, false)?;
    rename(&mut b, FMDB)?;
    check(&b)?;
    Ok(b)
}

pub fn part(heart: &[u8]) -> Res<Vec<u8>> {
    let mut b: Vec<u8> = dress(heart)?;
    for (old, new) in [MATERIAL, SHAPE] {
        rename_bfres_str(&mut b, old, new)?;
    }
    Ok(b)
}

fn add(m: &mut Made, rst: &Rst, from: &str, to: String, z: &[u8], old: usize, b: &[u8]) -> Res<()> {
    let size: u32 = rst.get(from).ok_or_else(|| bad(&format!("{from} has no size table entry")))?;
    if b.len() != old {
        return Err(bad(&format!("the dark copy of {from} changed its length")));
    }
    m.sizes.push((to.clone(), size));
    m.outs.push(Out { path: to, z: zs::compress_raw(b, zs::dict_of(z))?, old: 0, new: b.len() });
    Ok(())
}

pub fn stage(rf: &mut Romfs, rst: &Rst, keys: &BM<String, u64>, m: &mut Made) -> Res<()> {
    let z: Vec<u8> = rf.read(&source())?;
    let heart: Vec<u8> = rf.zs.decompress(&z)?;
    add(m, rst, &source(), file(), &z, heart.len(), &model(&heart, keys)?)?;
    for ((old, new), shade) in TEXTURES.into_iter().zip(SHADES) {
        let from: String = tex_file(old);
        let tz: Vec<u8> = rf.read(&from)?;
        let raw: Vec<u8> = rf.zs.decompress(&tz)?;
        add(m, rst, &from, tex_file(new), &tz, raw.len(), &texture(&raw, old, new, shade)?)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf as PB;

    use super::*;
    use crate::bfres;
    use crate::fres::model::{self, Model};
    use crate::song_models::NAMES;
    use crate::tex::image::Img;

    fn real() -> Option<Romfs> {
        let p: PB = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", p.display());
            return None;
        }
        Some(Romfs::open(&p).unwrap())
    }

    fn mean(b: &[u8], name: &str) -> [f64; 3] {
        let ts: Vec<Tex> = bntx::parse(b).unwrap();
        assert_eq!(ts.len(), 1);
        let img: Img = surface::decode(b, bntx::find(&ts, name).unwrap()).unwrap();
        let n: f64 = (img.px.len() / 4) as f64;
        [0, 1, 2].map(|k| img.px.chunks_exact(4).map(|c| f64::from(c[k])).sum::<f64>() / n)
    }

    #[test]
    fn feat_the_dark_heart_is_near_black_without_red_and_does_not_glow() {
        let Some(mut rf) = real() else { return };
        let mut seen: Vec<[f64; 3]> = Vec::new();
        for ((old, new), shade) in TEXTURES.into_iter().zip(SHADES) {
            let raw: Vec<u8> = rf.read_zs(&tex_file(old)).unwrap();
            let b: Vec<u8> = texture(&raw, old, new, shade).unwrap();
            let (was, now): ([f64; 3], [f64; 3]) = (mean(&raw, old), mean(&b, new));
            eprintln!("{old} {was:.1?} -> {new} {now:.1?}");
            assert!(was[0] > 40.0, "{old}: {was:?}");
            seen.push(now);
        }
        let [albedo, glow]: [[f64; 3]; 2] = seen.try_into().unwrap();
        assert!(albedo.iter().all(|v| *v > 0.0 && *v < 20.0), "{albedo:?}");
        assert!((albedo[0] - albedo[1]).abs() < 3.0 && (albedo[0] - albedo[2]).abs() < 3.0, "{albedo:?}");
        assert_eq!(glow, [0.0; 3]);
    }

    #[test]
    fn feat_the_dark_heart_is_the_same_mesh_with_only_its_own_textures() {
        let Some(mut rf) = real() else { return };
        let heart: Vec<u8> = rf.read_zs(&source()).unwrap();
        let keys: BM<String, u64> = bfres::keys(&rf.read_zs(NAMES).unwrap()).unwrap();
        let b: Vec<u8> = model(&heart, &keys).unwrap();
        let (old, new): (Model, Model) = (model::read(&heart).unwrap(), model::read(&b).unwrap());
        assert_eq!((new.ns, new.nm, new.na), (old.ns, old.nm, old.na));
        assert_eq!(b[new.gpu..new.gpu + new.gpu_size], heart[old.gpu..old.gpu + old.gpu_size]);
        assert_eq!(model::mat_name(&b, &new, 0).unwrap(), MATERIAL.0, "the heart's material animation still finds it");
        let ms: Vec<bfres::Mat> = bfres::mats(&b).unwrap();
        for nm in ["ns_transmission_rate", "ns_emission_intensity", "ns_param_scalar3"] {
            assert_eq!(bfres::read1(&b, bfres::scalar(&ms, MATERIAL.0, keys[nm]).unwrap().at).unwrap(), 0.0, "{nm}");
        }
        for (from, to) in TEXTURES {
            assert!(!b.windows(from.len()).any(|w| w == from.as_bytes()), "{from}");
            assert!(b.windows(to.len()).any(|w| w == to.as_bytes()), "{to}");
        }
    }

    #[test]
    fn feat_the_dark_files_are_new_and_take_the_size_entries_of_their_sources() {
        let Some(mut rf) = real() else { return };
        let rst: Rst = crate::rsizetable::load(&mut rf).unwrap();
        let keys: BM<String, u64> = bfres::keys(&rf.read_zs(NAMES).unwrap()).unwrap();
        let mut m: Made = Made::default();
        stage(&mut rf, &rst, &keys, &mut m).unwrap();
        let want: Vec<String> = vec![file(), tex_file(TEXTURES[0].1), tex_file(TEXTURES[1].1)];
        assert_eq!(m.outs.iter().map(|o| o.path.clone()).collect::<Vec<String>>(), want);
        for ((o, (path, size)), from) in m.outs.iter().zip(&m.sizes).zip(sources()) {
            assert_eq!(o.path, *path);
            assert_eq!(rst.get(&from), Some(*size));
            assert!(!rf.has(path).unwrap() && rst.get(path).is_none(), "{path}");
        }
    }
}
