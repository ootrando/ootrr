use std::cell::Cell;
use std::iter::Enumerate as En;
use std::slice::ChunksMut;
use std::sync::{Mutex, PoisonError};
use std::thread;

use crate::error::{Error, Res};
use crate::tex::astc::encode::{self, Shape};
use crate::tex::astc::recolor::{Done, Tables, recolor_sized};
use crate::tex::astc::{self, MAX_TEXELS};
use crate::tex::bc7;
use crate::tex::bcn;
use crate::tex::bntx::{self, Level, Tex};
use crate::tex::fit::Px;
use crate::tex::surface::{self, Kind};
use crate::tex::swizzle;

/// A colour map: what each colour of the game's picture becomes.
pub type Map<'a> = &'a (dyn Fn([u8; 3]) -> [u8; 3] + Sync);
pub type Zone<'a> = &'a (dyn Fn(f32, f32) -> u8 + Sync);
pub type ZoneMap<'a> = &'a (dyn Fn([u8; 3], u8) -> [u8; 3] + Sync);

/// Blocks handed to a worker at a time. Hard blocks sit together, so the runs are short.
const SHARE: usize = 512;
const SLOTS: usize = 1 << 16;
const FILLED: u64 = 1 << 63;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Count {
    pub blocks: usize,
    pub changed: usize,
    pub skipped: usize,
    pub skipped_textures: usize,
}

/// Remembers what recent colours became: a texture asks for the same few over and over, and
/// the map turns each through OKLab.
struct Memo<'a> {
    f: ZoneMap<'a>,
    slots: Vec<Cell<u64>>,
}

impl Memo<'_> {
    fn get(&self, c: [u8; 3], z: u8) -> [u8; 3] {
        let key: u64 = u32::from_le_bytes([c[0], c[1], c[2], z]) as u64;
        let slot: &Cell<u64> = &self.slots[(key.wrapping_mul(0x9e37_79b1) >> 12) as usize % SLOTS];
        let held: u64 = slot.get();
        if held & (FILLED | 0xffff_ffff) == FILLED | key {
            let [r, g, b, ..]: [u8; 8] = (held >> 32).to_le_bytes();
            return [r, g, b];
        }
        let n: [u8; 3] = (self.f)(c, z);
        slot.set(FILLED | key | (u32::from_le_bytes([n[0], n[1], n[2], 0]) as u64) << 32);
        n
    }
}

/// How one texture's blocks are recoloured.
struct Job<'a> {
    kind: Kind,
    srgb: bool,
    shape: Option<Shape>,
    tb: &'a Tables,
}

impl Job<'_> {
    /// Recolours one block. The new colours are worked out on the texels the block shows; its
    /// endpoints, which may lie far outside them, only suggest where to start.
    fn block(&self, blk: &mut [u8], map: &dyn Fn([u8; 3]) -> [u8; 3]) -> Done {
        let mut px: [Px; MAX_TEXELS] = [[0; 4]; MAX_TEXELS];
        let mut four: [Px; 16] = [[0; 4]; 16];
        let (cw, ch): (usize, usize) = self.kind.cell();
        let texels: usize = cw * ch;
        let mut raw: [u8; 16] = [0; 16];
        raw[..blk.len()].copy_from_slice(blk);
        let read: bool = match self.kind {
            Kind::Bc1 => bcn::decode_bc1(blk, &mut four),
            Kind::Bc3 => bcn::decode_bc3(blk, &mut four),
            Kind::Bc7 => bc7::decode(blk, &mut four),
            Kind::Astc(..) => astc::decode_block(&raw, cw, ch, self.srgb, &mut px),
        };
        if !read {
            // Only the endpoints of a three subset BC7 block can be reached.
            return if self.kind == Kind::Bc7 && bc7::recolor(blk, map) { Done::Changed } else { Done::Skipped };
        }
        if !matches!(self.kind, Kind::Astc(..)) {
            px[..16].copy_from_slice(&four);
        }
        let mut same: bool = true;
        for p in &mut px[..texels] {
            // A see-through BC1 texel has no colour to change.
            if self.kind == Kind::Bc1 && p[3] == 0 {
                continue;
            }
            let n: [u8; 3] = map([p[0], p[1], p[2]]);
            same &= n == p[..3];
            p[..3].copy_from_slice(&n);
        }
        if same {
            return Done::Same;
        }
        four.copy_from_slice(&px[..16]);
        match self.kind {
            Kind::Bc1 => bcn::encode_bc1(blk, &four, map),
            Kind::Bc3 => bcn::encode_bc3(blk, &four, map),
            Kind::Bc7 => bc7::encode(blk, &four, map),
            Kind::Astc(..) => {
                let mut first: [u8; 16] = raw;
                recolor_sized(&mut first, cw, ch, self.tb, map);
                if let Some(s) = &self.shape {
                    first = encode::encode(&px[..texels], &raw, &first, self.srgb, s, self.tb);
                }
                blk.copy_from_slice(&first);
            }
        }
        if *blk == raw[..blk.len()] { Done::Same } else { Done::Changed }
    }

    /// Recolours runs of blocks until none are left.
    fn run(&self, runs: &Mutex<En<ChunksMut<u8>>>, f: ZoneMap, zones: Option<&[u8]>) -> Count {
        let memo: Memo = Memo { f, slots: vec![Cell::new(0); SLOTS] };
        let mut n: Count = Count::default();
        loop {
            let next: Option<(usize, &mut [u8])> = runs.lock().unwrap_or_else(PoisonError::into_inner).next();
            let Some((r, data)) = next else {
                return n;
            };
            for (k, blk) in data.chunks_exact_mut(self.kind.bytes()).enumerate() {
                let z: u8 = zones.and_then(|zs| zs.get(r * SHARE + k)).copied().unwrap_or(0);
                let map = |c: [u8; 3]| memo.get(c, z);
                n.blocks += 1;
                match self.block(blk, &map) {
                    Done::Changed => n.changed += 1,
                    Done::Skipped => n.skipped += 1,
                    Done::Same => {}
                }
            }
        }
    }

    /// Runs over a texture's blocks, shared out between the machine's cores (the website's
    /// builder has only one). Each block stands alone, so the bytes do not depend on that.
    fn spread(&self, data: &mut [u8], f: ZoneMap, zones: Option<&[u8]>) -> Count {
        let blocks: usize = data.len() / self.kind.bytes();
        let cores: usize = thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
        let workers: usize = cores.min(blocks / SHARE);
        let runs: Mutex<En<ChunksMut<u8>>> = Mutex::new(data.chunks_mut(SHARE * self.kind.bytes()).enumerate());
        if workers < 2 {
            return self.run(&runs, f, zones);
        }
        thread::scope(|s| {
            let hs: Vec<thread::ScopedJoinHandle<Count>> = (0..workers).map(|_| s.spawn(|| self.run(&runs, f, zones))).collect();
            let mut n: Count = Count::default();
            for h in hs {
                match h.join() {
                    Ok(c) => n.add(c),
                    Err(e) => std::panic::resume_unwind(e),
                }
            }
            n
        })
    }
}

impl Count {
    fn add(&mut self, c: Count) {
        self.blocks += c.blocks;
        self.changed += c.changed;
        self.skipped += c.skipped;
        self.skipped_textures += c.skipped_textures;
    }
}

/// Recolours every texel of every texture in the file, mips included, in place.
pub fn repaint(b: &mut [u8], f: Map) -> Res<Count> {
    paint(b, None, &|c, _| f(c))
}

pub(crate) fn repaint_in(b: &mut [u8], zone: Zone, f: ZoneMap) -> Res<Count> {
    paint(b, Some(zone), f)
}

fn paint(b: &mut [u8], zone: Option<Zone>, f: ZoneMap) -> Res<Count> {
    let ts: Vec<Tex> = bntx::parse(b)?;
    let tb: Tables = Tables::new();
    let mut n: Count = Count::default();
    for (i, t) in ts.iter().enumerate() {
        let Some(k) = surface::kind(t.fmt) else {
            return Err(Error::Msg(format!("texture {} has format {:#x}, which cannot be recoloured", t.name, t.fmt)));
        };
        let end: usize = t.off.checked_add(t.size).filter(|e| *e <= b.len()).ok_or(Error::Format("the texture data leaves the file"))?;
        let shape: Option<Shape> = match k {
            Kind::Astc(w, h) => Some(Shape::new(w, h)),
            _ => None,
        };
        let zs: Option<Vec<u8>> = match zone {
            Some(z) => Some(zones(b, i, k, z)?),
            None => None,
        };
        let job: Job = Job { kind: k, srgb: t.fmt & 0xff == 6, shape, tb: &tb };
        n.add(job.spread(&mut b[t.off..end], f, zs.as_deref()));
    }
    Ok(n)
}

/// Repaints ASTC atlas textures and leaves other texture formats untouched.
pub fn atlas(b: &mut [u8], paint: impl Fn([u8; 3], f32, f32) -> [u8; 3]) -> Res<Count> {
    use crate::tex::swizzle;
    let textures: Vec<bntx::Tex> = bntx::parse(b)?;
    let mips: Vec<Vec<usize>> = bntx::mip_starts(b)?;
    let tables: Tables = Tables::new();
    let mut count: Count = Count::default();
    for (texture, starts) in textures.iter().zip(mips) {
        let Some(Kind::Astc(cw, ch)) = surface::kind(texture.fmt) else {
            count.skipped_textures += 1;
            continue;
        };
        let shape: Shape = Shape::new(cw, ch);
        let srgb: bool = texture.fmt & 0xff == 6;
        let mut texels: [[u8; 4]; MAX_TEXELS] = [[0; 4]; MAX_TEXELS];
        for (mip, start) in starts.iter().copied().enumerate() {
            let width: usize = (texture.w >> mip).max(1);
            let height: usize = (texture.h >> mip).max(1);
            let wb: usize = width.div_ceil(cw);
            let hb: usize = height.div_ceil(ch);
            let mut gobs: usize = texture.gobs;
            while gobs > 1 && hb <= 4 * gobs {
                gobs /= 2;
            }
            let end: usize = starts
                .get(mip + 1)
                .copied()
                .unwrap_or(texture.off + texture.size);
            let data: &mut [u8] = b
                .get_mut(start..end)
                .ok_or(Error::Format("atlas repaint: invalid mip bounds"))?;
            for by in 0..hb {
                for bx in 0..wb {
                    let address: usize = swizzle::addr(bx, by, wb, gobs);
                    let block: &mut [u8] = data
                        .get_mut(address..address + 16)
                        .ok_or(Error::Format("atlas repaint: block is outside mip"))?;
                    let mut original: [u8; 16] = [0; 16];
                    original.copy_from_slice(block);
                    count.blocks += 1;
                    if !astc::decode_block(&original, cw, ch, srgb, &mut texels) {
                        count.skipped += 1;
                        continue;
                    }
                    let u = |x: usize| ((bx * cw + x).min(width - 1) as f32 + 0.5) / width as f32;
                    let v = |y: usize| ((by * ch + y).min(height - 1) as f32 + 0.5) / height as f32;
                    let mut changed: bool = false;
                    for (index, pixel) in texels[..cw * ch].iter_mut().enumerate() {
                        let original = [pixel[0], pixel[1], pixel[2]];
                        let color: [u8; 3] = paint(original, u(index % cw), v(index / cw));
                        changed |= color != original;
                        pixel[..3].copy_from_slice(&color);
                    }
                    if !changed {
                        continue;
                    }
                    let mut first: [u8; 16] = original;
                    recolor_sized(&mut first, cw, ch, &tables, &|color| {
                        paint(color, u(cw / 2), v(ch / 2))
                    });
                    let out: [u8; 16] = encode::encode(
                        &texels[..cw * ch],
                        &original,
                        &first,
                        srgb,
                        &shape,
                        &tables,
                    );
                    if out != original {
                        block.copy_from_slice(&out);
                        count.changed += 1;
                    }
                }
            }
        }
    }
    Ok(count)
}

pub(crate) fn mid(i: usize, cell: usize, side: usize) -> f32 {
    (i * cell + ((i + 1) * cell).min(side)) as f32 / 2.0 / side as f32
}

fn zones(b: &[u8], i: usize, k: Kind, zone: Zone) -> Res<Vec<u8>> {
    let (t, ls): (Tex, Vec<Level>) = bntx::levels(b, i)?;
    let n: usize = bntx::layers(b, i)?;
    if n != 1 {
        return Err(Error::Msg(format!("{} holds {n} pictures in one, so an area cannot be placed on it", t.name)));
    }
    let ((cw, ch), bytes): ((usize, usize), usize) = (k.cell(), k.bytes());
    let per: usize = swizzle::BLOCK / bytes;
    let mut out: Vec<u8> = vec![0; t.size / bytes];
    for l in &ls {
        let (wb, hb): (usize, usize) = (l.w.div_ceil(cw), l.h.div_ceil(ch));
        let wide: usize = wb.div_ceil(per);
        for by in 0..hb {
            let y: f32 = mid(by, ch, l.h);
            for bx in 0..wb {
                let x: f32 = mid(bx, cw, l.w);
                let a: usize = l.off - t.off + swizzle::addr(bx / per, by, wide, l.gobs) + (bx % per) * bytes;
                *out.get_mut(a / bytes).ok_or_else(|| Error::Msg(format!("a block of {} lies outside its data", t.name)))? = zone(x, y);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tex::bntx::fixture::{Fake, build, chain};
    use crate::tex::bntx::game::{read, skins};
    use crate::tex::image::Img;

    fn paint(bx: usize, by: usize) -> [u8; 4] {
        [(bx * 30 + 20) as u8, (by * 40) as u8, 9, 200]
    }

    fn fake() -> Vec<u8> {
        build(&[Fake { name: "A", fmt: bntx::ASTC_4X4_SRGB, w: 20, h: 12, layout: 0, comp: [2, 3, 4, 5], rgba: paint }])
    }

    #[test]
    fn an_identity_repaint_reproduces_the_file() {
        let old: Vec<u8> = fake();
        let mut b: Vec<u8> = old.clone();
        let n: Count = repaint(&mut b, &|c| c).unwrap();
        assert_eq!(b, old);
        assert_eq!(n.changed, 0);
        assert!(n.blocks >= 15);
    }

    #[test]
    fn every_texel_follows_the_colour_map_and_the_size_stays() {
        let old: Vec<u8> = fake();
        let mut b: Vec<u8> = old.clone();
        let n: Count = repaint(&mut b, &|c| [c[2], c[0], c[1]]).unwrap();
        assert_eq!(b.len(), old.len());
        assert_eq!(n.changed, 15);
        let t: Tex = bntx::parse(&b).unwrap().remove(0);
        let (was, now): (Img, Img) = (surface::decode(&old, &t).unwrap(), surface::decode(&b, &t).unwrap());
        for y in 0..12 {
            for x in 0..20 {
                let (p, q): ([u8; 4], [u8; 4]) = (was.at(x, y), now.at(x, y));
                assert_eq!(q, [p[2], p[0], p[1], p[3]]);
            }
        }
    }

    #[test]
    fn atlas_repaints_astc_blocks_and_leaves_other_formats_alone() {
        let mut b: Vec<u8> = build(&[
            Fake { name: "Atlas", fmt: bntx::ASTC_4X4_SRGB, w: 8, h: 4, layout: 0, comp: [2, 3, 4, 5], rgba: paint },
            Fake { name: "Other", fmt: 0x1d01, w: 4, h: 4, layout: 0, comp: [2, 3, 4, 5], rgba: paint },
        ]);
        let ts: Vec<Tex> = bntx::parse(&b).unwrap();
        let old: Vec<u8> = b.clone();
        let count: Count = atlas(&mut b, |rgb, u, _| if u < 0.5 { [0, 0, 0] } else { rgb }).unwrap();
        assert_eq!((count.blocks, count.changed, count.skipped), (2, 1, 0));
        assert_eq!(count.skipped_textures, 1);
        assert_eq!(&b[ts[1].off..], &old[ts[1].off..]);
        let (image, _): (Img, usize) = bntx::decode(&b, &ts[0]).unwrap();
        assert_eq!(image.at(0, 0), [0, 0, 0, 200]);
        assert_eq!(image.at(4, 0), paint(1, 0));
    }

    #[test]
    fn unknown_formats_are_refused() {
        let mut b: Vec<u8> = build(&[Fake { name: "A", fmt: 0x1d01, w: 8, h: 8, layout: 0, comp: [2, 3, 4, 5], rgba: paint }]);
        assert!(repaint(&mut b, &|c| c).is_err());
    }

    const AREA: [f32; 4] = [0.25, 0.3, 0.6, 0.7];

    fn inside(x: f32, y: f32) -> bool {
        x >= AREA[0] && x < AREA[2] && y >= AREA[1] && y < AREA[3]
    }

    fn turn(c: [u8; 3]) -> [u8; 3] {
        if c[0] as u16 > c[1] as u16 + 20 { [c[1], c[0], c[2]] } else { c }
    }

    fn invert(c: [u8; 3], z: u8) -> [u8; 3] {
        if z == 1 { [255 - c[0], 255 - c[1], 255 - c[2]] } else { c }
    }

    fn scatter(x: f32, y: f32) -> u8 {
        (x * 8.0) as u8 + (y * 8.0) as u8 * 9
    }

    fn centre(i: usize, cell: usize, side: usize) -> f32 {
        let b: usize = i / cell;
        (b * cell + ((b + 1) * cell).min(side)) as f32 / 2.0 / side as f32
    }

    fn changed_by_level(old: &[u8], new: &[u8], i: usize, name: &str) -> Vec<usize> {
        let (t, ls): (Tex, Vec<Level>) = bntx::levels(new, i).unwrap();
        assert_eq!(t, bntx::parse(new).unwrap()[i], "{name}");
        let (cw, ch): (usize, usize) = surface::kind(t.fmt).unwrap().cell();
        let mut out: Vec<usize> = Vec::new();
        for (k, l) in ls.iter().enumerate() {
            let (was, now): (Img, Img) = (read(old, &t, l), read(new, &t, l));
            let mut n: usize = 0;
            for y in 0..l.h {
                for x in 0..l.w {
                    if was.at(x, y) == now.at(x, y) {
                        continue;
                    }
                    n += 1;
                    let (cx, cy): (f32, f32) = (centre(x, cw, l.w), centre(y, ch, l.h));
                    assert!(inside(cx, cy), "{name} level {k}: texel ({x}, {y}) changed, its block's centre ({cx}, {cy}) is outside the area");
                }
            }
            out.push(n);
        }
        out
    }

    #[test]
    fn feat_a_map_that_ignores_its_zone_gives_the_bytes_of_repaint_on_every_level() {
        let old: Vec<u8> = chain(&[Fake { name: "A", fmt: bntx::ASTC_4X4_SRGB, w: 40, h: 24, layout: 1, comp: [2, 3, 4, 5], rgba: paint }], 4);
        let (mut a, mut b): (Vec<u8>, Vec<u8>) = (old.clone(), old.clone());
        let n: Count = repaint(&mut a, &|c| [c[2], c[0], c[1]]).unwrap();
        let m: Count = repaint_in(&mut b, &scatter, &|c, _| [c[2], c[0], c[1]]).unwrap();
        assert_eq!((n, &a), (m, &b));
        assert_ne!(a, old);
    }

    #[test]
    fn feat_an_area_changes_only_the_blocks_inside_it_on_every_level_of_a_chain() {
        let a: Fake = Fake { name: "A", fmt: bntx::ASTC_4X4_SRGB, w: 64, h: 48, layout: 1, comp: [2, 3, 4, 5], rgba: paint };
        let small: Fake = Fake { name: "B", w: 40, h: 24, ..a };
        let old: Vec<u8> = chain(&[a, small], 4);
        let mut b: Vec<u8> = old.clone();
        repaint_in(&mut b, &|x, y| inside(x, y) as u8, &invert).unwrap();
        for (i, name) in ["A", "B"].into_iter().enumerate() {
            let n: Vec<usize> = changed_by_level(&old, &b, i, name);
            assert!(n[0] > 0 && n[1] > 0, "{name} {n:?}");
        }
    }

    #[test]
    fn feat_an_area_holds_its_blocks_past_the_first_run_of_blocks() {
        let old: Vec<u8> = chain(&[Fake { name: "A", fmt: bntx::ASTC_4X4_SRGB, w: 160, h: 120, layout: 0, comp: [2, 3, 4, 5], rgba: paint }], 1);
        let mut b: Vec<u8> = old.clone();
        repaint_in(&mut b, &|x, y| inside(x, y) as u8, &invert).unwrap();
        let n: Vec<usize> = changed_by_level(&old, &b, 0, "fixture");
        assert!(n[0] > 0, "{n:?}");
    }

    #[test]
    fn feat_the_memo_keeps_one_colour_apart_by_zone() {
        let memo: Memo = Memo { f: &invert, slots: vec![Cell::new(0); SLOTS] };
        assert_eq!(memo.get([10, 20, 30], 0), [10, 20, 30]);
        assert_eq!(memo.get([10, 20, 30], 1), [245, 235, 225]);
        assert_eq!(memo.get([10, 20, 30], 0), [10, 20, 30]);
    }

    #[test]
    fn feat_an_area_on_a_texture_of_several_pictures_or_with_misplaced_levels_is_refused() {
        let old: Vec<u8> = chain(&[Fake { name: "A", fmt: bntx::ASTC_4X4_SRGB, w: 64, h: 48, layout: 1, comp: [2, 3, 4, 5], rgba: paint }], 3);
        let o: usize = 0x48;
        let mut many: Vec<u8> = old.clone();
        many[o + 0x30..o + 0x34].copy_from_slice(&3u32.to_le_bytes());
        let why: String = repaint_in(&mut many, &|x, y| inside(x, y) as u8, &invert).unwrap_err().to_string();
        assert!(why.contains("holds 3 pictures"), "{why}");
        let mut moved: Vec<u8> = old.clone();
        let t: Tex = bntx::parse(&old).unwrap().remove(0);
        moved[o + 0xf8..o + 0x100].copy_from_slice(&((t.off + 16) as u64).to_le_bytes());
        let before: Vec<u8> = moved.clone();
        assert!(repaint_in(&mut moved, &|x, y| inside(x, y) as u8, &invert).is_err());
        assert_eq!(moved, before);
        assert!(repaint(&mut moved, &|c| [c[2], c[0], c[1]]).is_ok());
    }

    #[test]
    fn feat_repaint_in_with_no_area_gives_the_bytes_of_repaint_on_the_game_skins() {
        let Some(all) = skins() else {
            return;
        };
        for (name, raw) in all {
            let (mut a, mut b): (Vec<u8>, Vec<u8>) = (raw.clone(), raw.clone());
            let n: Count = repaint(&mut a, &turn).unwrap();
            let m: Count = repaint_in(&mut b, &scatter, &|c, _| turn(c)).unwrap();
            eprintln!("{name}: {} blocks, {} changed", n.blocks, n.changed);
            assert_eq!(n, m, "{name}");
            assert!(a == b, "{name}");
        }
    }

    #[test]
    fn feat_with_an_area_only_blocks_whose_centre_is_inside_change_on_every_mip_of_the_game_skins() {
        let Some(all) = skins() else {
            return;
        };
        let mut chains: usize = 0;
        for (name, raw) in all {
            let mut b: Vec<u8> = raw.clone();
            repaint_in(&mut b, &|x, y| inside(x, y) as u8, &invert).unwrap();
            let n: Vec<usize> = changed_by_level(raw, &b, 0, name);
            eprintln!("{name}: texels changed by level {n:?}");
            assert!(n[0] > 0, "{name}");
            if n.len() > 1 {
                assert!(n[1] > 0, "{name} {n:?}");
                chains += 1;
            }
        }
        assert!(chains >= 10, "{chains}");
    }
}
