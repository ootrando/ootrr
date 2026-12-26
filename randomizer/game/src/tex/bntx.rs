use crate::error::{Error, Res};
use crate::tex::astc;
use crate::tex::image::Img;
use crate::tex::surface;
use crate::tex::swizzle;

pub const ASTC_4X4_UNORM: u32 = 0x2d01;
pub const ASTC_4X4_SRGB: u32 = 0x2d06;
pub const MAX_SIDE: usize = 8192;
const MAX_TEX: usize = 8192;
const MAX_NAME: usize = 256;
const BLOCK_PX: usize = 4;
const TEXTURE_ARRAY_PTR: usize = 0x28;
const BRTI_MIP_COUNT: usize = 0x16;
const BRTI_MIP_ARRAY_PTR: usize = 0x70;
const GOB_ROWS: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tex {
    pub name: String,
    pub fmt: u32,
    pub w: usize,
    pub h: usize,
    pub gobs: usize,
    pub off: usize,
    pub size: usize,
    pub comp: [u8; 4],
}

fn bad(m: &'static str) -> Error {
    Error::Format(m)
}

fn u16_at(b: &[u8], o: usize) -> Res<usize> {
    let s: &[u8] = b.get(o..o.saturating_add(2)).ok_or(bad("bntx: the file ends inside a field"))?;
    Ok(u16::from_le_bytes([s[0], s[1]]) as usize)
}

fn u32_at(b: &[u8], o: usize) -> Res<u32> {
    let s: &[u8] = b.get(o..o.saturating_add(4)).ok_or(bad("bntx: the file ends inside a field"))?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn ptr_at(b: &[u8], o: usize) -> Res<usize> {
    let s: &[u8] = b.get(o..o.saturating_add(8)).ok_or(bad("bntx: the file ends inside a pointer"))?;
    let v: u64 = u64::from_le_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]);
    usize::try_from(v).ok().filter(|p| *p < b.len()).ok_or(bad("bntx: a pointer leaves the file"))
}

fn info(b: &[u8], o: usize) -> Res<Tex> {
    if b.get(o..o.saturating_add(4)) != Some(b"BRTI".as_slice()) {
        return Err(bad("bntx: a texture entry has no BRTI tag"));
    }
    let w: usize = u32_at(b, o + 0x24)? as usize;
    let h: usize = u32_at(b, o + 0x28)? as usize;
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
        return Err(bad("bntx: a texture size is outside the supported range"));
    }
    let layout: u32 = u32_at(b, o + 0x34)?;
    let np: usize = ptr_at(b, o + 0x60)?;
    let n: usize = u16_at(b, np)?;
    if n > MAX_NAME {
        return Err(bad("bntx: a texture name is too long"));
    }
    let raw: &[u8] = b.get(np + 2..np + 2 + n).ok_or(bad("bntx: a texture name leaves the file"))?;
    let mips: usize = ptr_at(b, o + BRTI_MIP_ARRAY_PTR)?;
    Ok(Tex {
        name: String::from_utf8_lossy(raw).into_owned(),
        fmt: u32_at(b, o + 0x1c)?,
        w,
        h,
        gobs: 1 << (layout & 7),
        off: ptr_at(b, mips)?,
        size: u32_at(b, o + 0x50)? as usize,
        comp: u32_at(b, o + 0x58)?.to_le_bytes(),
    })
}

pub fn parse(b: &[u8]) -> Res<Vec<Tex>> {
    if b.len() < 0x40 || &b[..4] != b"BNTX" {
        return Err(bad("bntx: bad magic"));
    }
    let n: usize = u32_at(b, 0x24)? as usize;
    if n > MAX_TEX {
        return Err(bad("bntx: too many textures"));
    }
    let arr: usize = ptr_at(b, TEXTURE_ARRAY_PTR)?;
    let mut out: Vec<Tex> = Vec::with_capacity(n);
    for i in 0..n {
        out.push(info(b, ptr_at(b, arr + 8 * i)?)?);
    }
    Ok(out)
}

pub fn mip_starts(b: &[u8]) -> Res<Vec<Vec<usize>>> {
    let textures: Vec<Tex> = parse(b)?;
    let array: usize = ptr_at(b, TEXTURE_ARRAY_PTR)?;
    (0..textures.len())
        .map(|index| {
            let info: usize = ptr_at(b, array + index * 8)?;
            let count: usize = u16_at(b, info + BRTI_MIP_COUNT)?;
            if count == 0 || count > 16 {
                return Err(bad("bntx: unsupported mip count"));
            }
            let pointers: usize = ptr_at(b, info + BRTI_MIP_ARRAY_PTR)?;
            (0..count)
                .map(|mip| ptr_at(b, pointers + mip * 8))
                .collect()
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Level {
    pub off: usize,
    pub w: usize,
    pub h: usize,
    pub gobs: usize,
}

fn entry(b: &[u8], i: usize) -> Res<usize> {
    ptr_at(b, ptr_at(b, TEXTURE_ARRAY_PTR)? + 8 * i)
}

pub(crate) fn levels(b: &[u8], i: usize) -> Res<(Tex, Vec<Level>)> {
    let o: usize = entry(b, i)?;
    let t: Tex = info(b, o)?;
    if u16_at(b, o + 0x12)? != 0 {
        return Err(Error::Msg(format!("{} is not laid out in GOBs", t.name)));
    }
    let (cw, ch, bytes): (usize, usize, usize) = match surface::kind(t.fmt) {
        Some(k) => (k.cell().0, k.cell().1, k.bytes()),
        None if surface::grey(t.fmt) => (4, 4, 8),
        None => return Err(Error::Msg(format!("{} has format {:#x}, whose blocks are not known", t.name, t.fmt))),
    };
    let n: usize = u16_at(b, o + BRTI_MIP_COUNT)?;
    let arr: usize = ptr_at(b, o + BRTI_MIP_ARRAY_PTR)?;
    let mut out: Vec<Level> = Vec::with_capacity(n);
    for l in 0..n {
        let (w, h): (usize, usize) = ((t.w >> l).max(1), (t.h >> l).max(1));
        let hb: usize = h.div_ceil(ch);
        let mut gobs: usize = t.gobs;
        while gobs > 1 && hb <= gobs * GOB_ROWS / 2 {
            gobs /= 2;
        }
        out.push(Level { off: ptr_at(b, arr + 8 * l)?, w, h, gobs });
    }
    let end: usize = t.off + t.size;
    for (i, l) in out.iter().enumerate() {
        let wide: usize = (l.w.div_ceil(cw) * bytes).div_ceil(swizzle::BLOCK);
        let next: usize = out.get(i + 1).map_or(end, |x| x.off);
        if l.off < t.off || l.off + swizzle::span(wide, l.h.div_ceil(ch), l.gobs) > next {
            return Err(Error::Msg(format!("mip level {i} of {} does not fit where the file puts it", t.name)));
        }
    }
    Ok((t, out))
}

pub(crate) fn layers(b: &[u8], i: usize) -> Res<usize> {
    let o: usize = entry(b, i)?;
    Ok(u32_at(b, o + 0x2c)?.max(1) as usize * u32_at(b, o + 0x30)?.max(1) as usize)
}

pub fn find<'a>(ts: &'a [Tex], name: &str) -> Option<&'a Tex> {
    ts.iter().find(|t| t.name == name)
}

pub fn supported(fmt: u32) -> bool {
    fmt == ASTC_4X4_UNORM || fmt == ASTC_4X4_SRGB
}

pub fn decode(b: &[u8], t: &Tex) -> Res<(Img, usize)> {
    if !supported(t.fmt) {
        return Err(Error::Msg(format!("bntx: texture {} has format {:#x}, only ASTC 4x4 is read", t.name, t.fmt)));
    }
    let srgb: bool = t.fmt == ASTC_4X4_SRGB;
    let wb: usize = t.w.div_ceil(BLOCK_PX);
    let hb: usize = t.h.div_ceil(BLOCK_PX);
    let data: &[u8] = b.get(t.off..).ok_or(bad("bntx: the texture data starts outside the file"))?;
    let mut im: Img = Img::new(t.w, t.h);
    let mut px: [[u8; 4]; 16] = [[0; 4]; 16];
    let mut failed: usize = 0;
    for by in 0..hb {
        for bx in 0..wb {
            let a: usize = swizzle::addr(bx, by, wb, t.gobs);
            let s: &[u8] = data.get(a..a + swizzle::BLOCK).ok_or(bad("bntx: the texture data leaves the file"))?;
            let mut blk: [u8; 16] = [0; 16];
            blk.copy_from_slice(s);
            if !astc::decode_block(&blk, BLOCK_PX, BLOCK_PX, srgb, &mut px) {
                px = [astc::BAD; 16];
                failed += 1;
            }
            for (i, c) in px.iter().enumerate() {
                let x: usize = bx * BLOCK_PX + i % BLOCK_PX;
                let y: usize = by * BLOCK_PX + i / BLOCK_PX;
                if x < t.w && y < t.h {
                    im.put(x, y, *c);
                }
            }
        }
    }
    im.pick(t.comp);
    Ok((im, failed))
}

#[cfg(any(test, feature = "fixtures"))]
pub mod fixture {
    use crate::tex::swizzle;

    pub struct Fake {
        pub name: &'static str,
        pub fmt: u32,
        pub w: usize,
        pub h: usize,
        pub layout: u32,
        pub comp: [u8; 4],
        pub rgba: fn(usize, usize) -> [u8; 4],
    }

    fn void(c: [u8; 4]) -> [u8; 16] {
        let mut x: u128 = 0xdfc | 0xffff_ffff_ffff_f000u128;
        for (i, v) in c.iter().enumerate() {
            x |= ((*v as u128) << 8 | *v as u128) << (64 + 16 * i);
        }
        x.to_le_bytes()
    }

    fn le64(out: &mut [u8], o: usize, v: usize) {
        out[o..o + 8].copy_from_slice(&(v as u64).to_le_bytes());
    }

    fn le32(out: &mut [u8], o: usize, v: u32) {
        out[o..o + 4].copy_from_slice(&v.to_le_bytes());
    }

    pub fn build(fs: &[Fake]) -> Vec<u8> {
        chain(fs, 1)
    }

    pub fn chain(fs: &[Fake], levels: usize) -> Vec<u8> {
        let arr: usize = 0x40;
        let head: usize = 0xf8 + 8 * levels;
        let mut heads: usize = arr + 8 * fs.len();
        let mut out: Vec<u8> = vec![0; heads + fs.len() * head];
        out[..4].copy_from_slice(b"BNTX");
        out[0x20..0x24].copy_from_slice(b"Fake");
        le32(&mut out, 0x24, fs.len() as u32);
        le64(&mut out, 0x28, arr);
        for (i, f) in fs.iter().enumerate() {
            let o: usize = heads;
            heads += head;
            le64(&mut out, arr + 8 * i, o);
            out[o..o + 4].copy_from_slice(b"BRTI");
            le32(&mut out, o + 0x1c, f.fmt);
            le32(&mut out, o + 0x24, f.w as u32);
            le32(&mut out, o + 0x28, f.h as u32);
            le32(&mut out, o + 0x34, f.layout);
            out[o + 0x58..o + 0x5c].copy_from_slice(&f.comp);
            le64(&mut out, o + 0x60, o + 0x80);
            out[o + 0x80..o + 0x82].copy_from_slice(&(f.name.len() as u16).to_le_bytes());
            out[o + 0x82..o + 0x82 + f.name.len()].copy_from_slice(f.name.as_bytes());
            out[o + 0x16..o + 0x18].copy_from_slice(&(levels as u16).to_le_bytes());
            le64(&mut out, o + 0x70, o + 0xf0);
            let start: usize = out.len();
            let mut at: usize = start;
            for l in 0..levels {
                let (wb, hb): (usize, usize) = ((f.w >> l).max(1).div_ceil(4), (f.h >> l).max(1).div_ceil(4));
                let mut gobs: usize = 1 << (f.layout & 7);
                while gobs > 1 && hb * 2 <= gobs * 8 {
                    gobs /= 2;
                }
                at = start + (at - start).div_ceil(512 * gobs) * 512 * gobs;
                let span: usize = swizzle::span(wb, hb, gobs);
                le64(&mut out, o + 0xf0 + 8 * l, at);
                out.resize(at + span, 0);
                for by in 0..hb {
                    for bx in 0..wb {
                        let a: usize = at + swizzle::addr(bx, by, wb, gobs);
                        out[a..a + 16].copy_from_slice(&void((f.rgba)(bx, by)));
                    }
                }
                at += span;
            }
            le32(&mut out, o + 0x50, (at - start) as u32);
        }
        out
    }
}

#[cfg(test)]
pub(crate) mod game {
    use std::path::PathBuf as PB;
    use std::sync::OnceLock;

    use crate::romfs::Romfs;
    use crate::tex::bntx::{self, Level, Tex};
    use crate::tex::image::Img;
    use crate::tex::surface;

    const SIZES: [usize; 3] = [768, 1152, 1536];
    const CALLERS: [&str; 10] = [
        "Mt_Body_Enemy_Beamos_Alb",
        "Mt_Mecha_Enemy_Beamos_Alb",
        "Mt_Obj_Dungeon_SmallKey_Alb",
        "Mt_Item_Dungeon_BossKey_Emc",
        "Rock_Pot_A_Alb",
        "Mt_Harp_Sheik_Item_Harp_Sheik_Alb",
        "Mt_Vest_Player_Adult_Alb",
        "Mt_Hairs_Player_Adult_Alb",
        "Mt_Weapon_Shield_Mirror_Alb",
        "Eye_Inner_Iris_CmnTex_Chara_Eye_Alb",
    ];

    fn romfs() -> Option<Romfs> {
        let root: PB = crate::test_romfs::env_var().map(PB::from).ok().filter(|p| p.join("Pack").join("ZsDic.pack.zs").is_file())?;
        Some(Romfs::open(&root).unwrap())
    }

    fn load() -> Option<Vec<(String, Vec<u8>)>> {
        let mut rf: Romfs = romfs()?;
        let mut names: Vec<String> = rf.list("Tex").unwrap().into_iter().filter(|n| n.contains("_Enemy_") && n.contains("_Alb")).collect();
        names.sort();
        let (mut fmts, mut sizes): (Vec<u32>, Vec<usize>) = (Vec::new(), Vec::new());
        let mut out: Vec<(String, Vec<u8>)> = Vec::new();
        for n in names {
            let b: Vec<u8> = rf.read_zs(&n).unwrap();
            let Some(t) = bntx::parse(&b).unwrap().first().cloned() else { continue };
            let new_size: bool = SIZES.contains(&t.w) && !sizes.contains(&t.w);
            if surface::kind(t.fmt).is_none() || t.w.min(t.h) < 64 || (fmts.contains(&t.fmt) && !new_size) {
                continue;
            }
            fmts.push(t.fmt);
            sizes.push(t.w);
            out.push((n, b));
        }
        for c in CALLERS {
            let n: String = format!("Tex/{c}.bntx.zs");
            out.push((n.clone(), rf.read_zs(&n).unwrap()));
        }
        Some(out)
    }

    pub fn file(path: &str) -> Option<Vec<u8>> {
        Some(romfs()?.read_zs(path).unwrap())
    }

    pub fn skins() -> Option<&'static [(String, Vec<u8>)]> {
        static ALL: OnceLock<Option<Vec<(String, Vec<u8>)>>> = OnceLock::new();
        ALL.get_or_init(load).as_deref()
    }

    pub fn read(b: &[u8], t: &Tex, l: &Level) -> Img {
        surface::decode(b, &Tex { off: l.off, w: l.w, h: l.h, gobs: l.gobs, ..t.clone() }).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::fixture::{Fake, build, chain};
    use super::game::{read, skins};
    use super::*;

    fn checker(bx: usize, by: usize) -> [u8; 4] {
        [(bx * 20) as u8, (by * 30) as u8, 7, if (bx + by) % 2 == 0 { 255 } else { 64 }]
    }

    fn grey(bx: usize, _: usize) -> [u8; 4] {
        [(bx * 50) as u8, 1, 2, 200]
    }

    fn two() -> Vec<u8> {
        build(&[
            Fake { name: "First_00", fmt: ASTC_4X4_SRGB, w: 21, h: 37, layout: 1, comp: [2, 3, 4, 5], rgba: checker },
            Fake { name: "Second", fmt: ASTC_4X4_UNORM, w: 8, h: 4, layout: 0, comp: [2, 2, 2, 5], rgba: grey },
        ])
    }

    #[test]
    fn mip_starts_match_the_base_texture_and_read_the_next_level() {
        let mut b: Vec<u8> = two();
        let ts: Vec<Tex> = parse(&b).unwrap();
        let base: usize = ts[0].off;
        let second: usize = ts[1].off;
        assert_eq!(mip_starts(&b).unwrap(), vec![vec![base], vec![second]]);

        let entry: usize = 0x40 + 16;
        let count: usize = entry + BRTI_MIP_COUNT;
        b[count..count + 2].copy_from_slice(&2u16.to_le_bytes());
        let next: usize = base + 16;
        b[entry + 0xf8..entry + 0x100].copy_from_slice(&(next as u64).to_le_bytes());
        assert_eq!(mip_starts(&b).unwrap(), vec![vec![base, next], vec![second]]);
        b[count..count + 2].fill(0);
        assert!(mip_starts(&b).is_err());
    }

    #[test]
    fn a_fake_container_lists_its_textures() {
        let b: Vec<u8> = two();
        let ts: Vec<Tex> = parse(&b).unwrap();
        assert_eq!(ts.len(), 2);
        assert_eq!((ts[0].name.as_str(), ts[0].w, ts[0].h, ts[0].gobs, ts[0].fmt), ("First_00", 21, 37, 2, ASTC_4X4_SRGB));
        assert_eq!((ts[1].name.as_str(), ts[1].comp), ("Second", [2, 2, 2, 5]));
        assert!(find(&ts, "Second").is_some());
        assert!(find(&ts, "second").is_none());
    }

    #[test]
    fn decode_places_every_block_and_crops_the_edge() {
        let b: Vec<u8> = two();
        let ts: Vec<Tex> = parse(&b).unwrap();
        let (im, failed): (Img, usize) = decode(&b, &ts[0]).unwrap();
        assert_eq!((im.w, im.h, failed), (21, 37, 0));
        for (x, y) in [(0, 0), (3, 3), (4, 0), (20, 36), (17, 9), (9, 33)] {
            assert_eq!(im.at(x, y), checker(x / 4, y / 4), "{x} {y}");
        }
        let (g, _): (Img, usize) = decode(&b, &ts[1]).unwrap();
        assert_eq!(g.at(5, 2), [50, 50, 50, 200]);
    }

    #[test]
    fn broken_blocks_are_counted_and_painted() {
        let mut b: Vec<u8> = two();
        let ts: Vec<Tex> = parse(&b).unwrap();
        let a: usize = ts[1].off + swizzle::addr(1, 0, 2, 1);
        b[a..a + 16].fill(0);
        let (g, failed): (Img, usize) = decode(&b, &ts[1]).unwrap();
        assert_eq!(failed, 1);
        assert_eq!(g.at(4, 0), [255, 255, 255, 255]);
        assert_eq!(g.at(0, 0), [0, 0, 0, 200]);
    }

    #[test]
    fn damaged_files_are_refused() {
        let b: Vec<u8> = two();
        assert!(parse(&b[..0x30]).is_err());
        assert!(parse(b"nope").is_err());
        let mut c: Vec<u8> = b.clone();
        c[0] = b'X';
        assert!(parse(&c).is_err());
        let mut d: Vec<u8> = b.clone();
        d[0x28..0x30].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(parse(&d).is_err());
        let mut e: Vec<u8> = b.clone();
        e[0x24..0x28].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(parse(&e).is_err());
        let ts: Vec<Tex> = parse(&b).unwrap();
        let cut: usize = ts[0].off + 64;
        assert!(decode(&b[..cut], &ts[0]).is_err());
        let mut f: Tex = ts[0].clone();
        f.fmt = 0x1d01;
        assert!(decode(&b, &f).is_err());
        let mut g: Vec<u8> = b.clone();
        let o: usize = 0x40 + 16;
        g[o + 0x24..o + 0x28].copy_from_slice(&0u32.to_le_bytes());
        assert!(parse(&g).is_err());
    }

    #[test]
    fn feat_the_mip_rule_finds_every_level_of_a_chain_and_refuses_one_out_of_place() {
        let b: Vec<u8> = chain(&[Fake { name: "A", fmt: ASTC_4X4_SRGB, w: 200, h: 120, layout: 4, comp: [2, 3, 4, 5], rgba: checker }], 8);
        let (t, ls): (Tex, Vec<Level>) = levels(&b, 0).unwrap();
        let got: Vec<(usize, usize, usize)> = ls.iter().map(|l| (l.w, l.h, l.gobs)).collect();
        assert_eq!(got, [(200, 120, 4), (100, 60, 2), (50, 30, 1), (25, 15, 1), (12, 7, 1), (6, 3, 1), (3, 1, 1), (1, 1, 1)]);
        assert_eq!(ls[0].off, t.off);
        for (k, l) in ls.iter().enumerate().take(4) {
            let im: Img = read(&b, &t, l);
            for (x, y) in [(0, 0), (l.w - 1, l.h - 1), (l.w / 2, l.h / 3)] {
                assert_eq!(im.at(x, y), checker(x / 4, y / 4), "level {k} at {x} {y}");
            }
        }
        assert_eq!(layers(&b, 0).unwrap(), 1);
        let mut bad: Vec<u8> = b.clone();
        let o: usize = 0x40 + 8;
        let at: usize = o + 0xf0 + 8;
        bad[at..at + 8].copy_from_slice(&((t.off + 512) as u64).to_le_bytes());
        let why: String = levels(&bad, 0).unwrap_err().to_string();
        assert!(why.contains("mip level 0 of A"), "{why}");
        let mut arr: Vec<u8> = b.clone();
        arr[o + 0x30..o + 0x34].copy_from_slice(&3u32.to_le_bytes());
        assert_eq!(layers(&arr, 0).unwrap(), 3);
    }

    fn gap(got: &Img, top: &Img) -> Option<f64> {
        if top.w % got.w != 0 || top.h % got.h != 0 {
            return None;
        }
        let (fx, fy): (usize, usize) = (top.w / got.w, top.h / got.h);
        let mut sum: f64 = 0.0;
        for y in 0..got.h {
            for x in 0..got.w {
                let mut acc: [f64; 3] = [0.0; 3];
                for sy in y * fy..(y + 1) * fy {
                    for sx in x * fx..(x + 1) * fx {
                        let c: [u8; 4] = top.at(sx, sy);
                        for k in 0..3 {
                            acc[k] += c[k] as f64;
                        }
                    }
                }
                let c: [u8; 4] = got.at(x, y);
                for k in 0..3 {
                    sum += (acc[k] / (fx * fy) as f64 - c[k] as f64).abs();
                }
            }
        }
        Some(sum / (got.w * got.h * 3) as f64)
    }

    #[test]
    fn feat_every_mip_of_the_enemy_skins_looks_like_the_first_shrunk() {
        let Some(all) = skins() else {
            return;
        };
        let (mut right, mut wrong, mut n, mut worst): (f64, f64, usize, f64) = (0.0, 0.0, 0, 0.0);
        for (name, b) in all {
            let (t, ls): (Tex, Vec<Level>) = levels(b, 0).unwrap();
            let top: Img = read(b, &t, &ls[0]);
            for (k, l) in ls.iter().enumerate().skip(1).filter(|(_, l)| l.w.min(l.h) >= 8) {
                let Some(got) = gap(&read(b, &t, l), &top) else {
                    continue;
                };
                let Some(off) = gap(&read(b, &t, &Level { off: ls[k - 1].off, ..l.clone() }), &top) else {
                    continue;
                };
                eprintln!("{name} {:#x} {}x{} level {k} ({}x{}, {} gobs): {got:.2} from level 0 shrunk, {off:.2} when read at level {}'s place", t.fmt, t.w, t.h, l.w, l.h, l.gobs, k - 1);
                assert!(got < off, "{name} level {k}: {got} {off}");
                right += got;
                wrong += off;
                worst = worst.max(got);
                n += 1;
            }
        }
        eprintln!("{} textures, {n} levels: mean gap {:.2} (worst {worst:.2}), read from the level before: {:.2}", all.len(), right / n as f64, wrong / n as f64);
        assert!(n > 100, "{n}");
        assert!(right / (n as f64) < 6.0, "{right}");
        assert!(wrong > 3.0 * right, "{wrong} {right}");
    }
}
