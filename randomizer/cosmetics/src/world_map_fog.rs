use crate::error::{Error as E, Res};
use crate::tex::astc::encode::{self, Shape};
use crate::tex::astc::recolor::Tables;
use crate::tex::bntx::{self, Tex};
use crate::tex::image::Img;
use crate::tex::swizzle;

pub const FILE: &str = "UI/Layout2Archive/Common.Product.100.Nin_Ounce_NVN2.bntx.zs";
const PREFIX: &str = "MapTexWorldCloud_";
const BORDER: &str = "99";
const FOREST: &str = "29";
const BORDER_SOLID: u8 = 230;

const CLOUDS: [(&str, &[&str]); 26] = [
    ("05", &[]),
    ("07", &[]),
    ("08", &["07"]),
    ("09", &["07", "08"]),
    ("10", &["07", "08", "09"]),
    ("12", &["32"]),
    ("14", &["31"]),
    ("15", &["14", "31"]),
    ("16", &["14", "15", "31"]),
    ("17", &["30"]),
    ("18", &["14", "15", "16", "17", "30", "31"]),
    ("21", &["05"]),
    ("22", &["05", "21"]),
    ("23", &["12", "32"]),
    ("24", &[]),
    ("25", &[]),
    ("26", &["25"]),
    ("27", &[]),
    ("28", &["05", "07", "08", "09", "10", "12", "14", "15", "16", "21", "22", "23", "24", "25", "26", "27", "31", "32", "33", "34", "35"]),
    (
        FOREST,
        &["05", "07", "08", "09", "10", "12", "14", "15", "16", "17", "18", "21", "22", "23", "24", "25", "26", "27", "28", "30", "31", "32", "33", "34", "35"],
    ),
    ("30", &[]),
    ("31", &[]),
    ("32", &[]),
    ("33", &[]),
    ("34", &[]),
    ("35", &[]),
];

struct Mask {
    tex: Tex,
    red: Vec<u8>,
}

fn load(raw: &[u8], ts: &[Tex], id: &str) -> Res<Mask> {
    let name: String = format!("{PREFIX}{id}");
    let tex: Tex = bntx::find(ts, &name).cloned().ok_or_else(|| E::Msg(format!("world map fog: {name} is missing, the game files differ")))?;
    let (im, failed): (Img, usize) = bntx::decode(raw, &tex)?;
    if failed > 0 {
        return Err(E::Msg(format!("world map fog: {name} has blocks that do not decode")));
    }
    let red: Vec<u8> = im.px.chunks_exact(4).map(|p| p[0]).collect();
    Ok(Mask { tex, red })
}

fn widened(v: u8) -> u8 {
    v.saturating_mul(2)
}

fn hole(v: u8) -> u8 {
    v.saturating_sub(127).saturating_mul(2)
}

fn border_hole(v: u8) -> u8 {
    v.saturating_sub(BORDER_SOLID - 1).saturating_mul(10)
}

fn deepen(into: &mut [u8], from: &[u8], f: fn(u8) -> u8) {
    for (a, b) in into.iter_mut().zip(from) {
        *a = (*a).max(f(*b));
    }
}

fn without(v: u8, h: u8) -> u8 {
    let left: u32 = u32::from(widened(v)) * u32::from(255 - h);
    ((left + 127) / 255) as u8
}

fn draw(raw: &mut [u8], m: &Mask, new: &[u8], shape: &Shape, tb: &Tables) -> Res<()> {
    let t: &Tex = &m.tex;
    let (wb, hb): (usize, usize) = (t.w.div_ceil(4), t.h.div_ceil(4));
    let srgb: bool = t.fmt == bntx::ASTC_4X4_SRGB;
    for by in 0..hb {
        for bx in 0..wb {
            let at: [usize; 16] = std::array::from_fn(|i| (by * 4 + i / 4).min(t.h - 1) * t.w + (bx * 4 + i % 4).min(t.w - 1));
            if at.iter().all(|i| new[*i] == m.red[*i]) {
                continue;
            }
            let want: [[u8; 4]; 16] = at.map(|i| [new[i], new[i], new[i], 255]);
            let blk: [u8; 16] = encode::fresh(&want, srgb, shape, tb);
            let a: usize = t.off + swizzle::addr(bx, by, wb, t.gobs);
            raw.get_mut(a..a + swizzle::BLOCK).ok_or(E::Format("world map fog: a block leaves the file"))?.copy_from_slice(&blk);
        }
    }
    Ok(())
}

pub fn cut(raw: &mut [u8]) -> Res<()> {
    let ts: Vec<Tex> = bntx::parse(raw)?;
    let border: Mask = load(raw, &ts, BORDER)?;
    let masks: Vec<(&str, Mask)> = CLOUDS.iter().map(|(id, _)| Ok((*id, load(raw, &ts, id)?))).collect::<Res<Vec<(&str, Mask)>>>()?;
    if masks.iter().any(|(_, m)| m.red.len() != border.red.len()) {
        return Err(E::Format("world map fog: the clouds are not all one size, the game files differ"));
    }
    if masks.iter().any(|(id, m)| *id == FOREST && m.red.iter().any(|v| *v != 255)) {
        return Err(E::Format("world map fog: the Kokiri Forest cloud does not cover the whole map, the game files differ"));
    }
    let shape: Shape = Shape::new(4, 4);
    let tb: Tables = Tables::new();
    for ((id, inner), (_, m)) in CLOUDS.iter().zip(&masks) {
        let mut holes: Vec<u8> = vec![0; m.red.len()];
        for (_, c) in masks.iter().filter(|(c, _)| inner.contains(c)) {
            deepen(&mut holes, &c.red, hole);
        }
        if *id == FOREST {
            deepen(&mut holes, &border.red, border_hole);
        }
        let new: Vec<u8> = m.red.iter().zip(&holes).map(|(v, h)| without(*v, *h)).collect();
        draw(raw, m, &new, &shape, &tb)?;
    }
    Ok(())
}

pub fn drawn(raw: &[u8]) -> bool {
    bntx::parse(raw).and_then(|ts| load(raw, &ts, FOREST)).is_ok_and(|m| m.red.iter().any(|v| *v < 128))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::romfs::Romfs;
    use std::path::PathBuf as PB;
    use std::sync::OnceLock;

    const FIELD: &str = "28";
    const MARKET: &str = "26";
    const COLOSSUS: &str = "07";
    const JOINS: [&str; 3] = ["33", "34", "35"];
    const SOLID: u8 = 225;
    const CLEAR: u8 = 12;

    struct Real {
        old: Vec<u8>,
        new: Vec<u8>,
        was: Vec<(&'static str, Vec<u8>)>,
        now: Vec<(&'static str, Vec<u8>)>,
    }

    fn reds(raw: &[u8]) -> Vec<(&'static str, Vec<u8>)> {
        let ts: Vec<Tex> = bntx::parse(raw).unwrap();
        CLOUDS.iter().map(|(id, _)| *id).chain([BORDER]).map(|id| (id, load(raw, &ts, id).unwrap().red)).collect()
    }

    fn real() -> Option<&'static Real> {
        static R: OnceLock<Option<Real>> = OnceLock::new();
        R.get_or_init(|| {
            let p: PB = ootrr_game::test_romfs::path();
            if !p.is_dir() {
                eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", p.display());
                return None;
            }
            let old: Vec<u8> = Romfs::open(&p).unwrap().read_zs(FILE).unwrap();
            let mut new: Vec<u8> = old.clone();
            let t: std::time::Instant = std::time::Instant::now();
            cut(&mut new).unwrap();
            eprintln!("cut in {} ms", t.elapsed().as_millis());
            let (was, now): (Vec<(&str, Vec<u8>)>, Vec<(&str, Vec<u8>)>) = (reds(&old), reds(&new));
            Some(Real { old, new, was, now })
        })
        .as_ref()
    }

    fn of<'a>(ms: &'a [(&'static str, Vec<u8>)], id: &str) -> &'a [u8] {
        &ms.iter().find(|(n, _)| *n == id).unwrap().1
    }

    fn fog(ms: &[(&'static str, Vec<u8>)], visited: &[&str]) -> Vec<u8> {
        let mut out: Vec<u8> = vec![0; ms[0].1.len()];
        for (_, m) in ms.iter().filter(|(id, _)| !visited.contains(id)) {
            deepen(&mut out, m, |v| v);
        }
        out
    }

    fn heart(r: &Real, id: &str) -> Vec<usize> {
        let around: Vec<&str> = CLOUDS.iter().filter(|(p, inner)| inner.contains(&id) || *p == id).map(|(p, _)| *p).collect();
        let rest: Vec<u8> = fog(&r.was, &around);
        let own: &[u8] = of(&r.was, id);
        (0..own.len()).filter(|i| own[*i] == 255 && rest[*i] == 0).collect()
    }

    fn only(id: &str, still: &[&str]) {
        let Some(r) = real() else { return };
        let seen: Vec<u8> = fog(&r.now, &[id]);
        let mine: Vec<usize> = heart(r, id);
        assert!(!mine.is_empty(), "{id}");
        assert!(mine.iter().all(|i| seen[*i] <= CLEAR), "{id} stays fogged");
        for s in still {
            let theirs: Vec<usize> = heart(r, s);
            assert!(!theirs.is_empty(), "{s}");
            assert!(theirs.iter().all(|i| seen[*i] >= SOLID), "{s} clears with {id}");
        }
    }

    #[test]
    fn feat_visiting_only_the_colossus_clears_only_the_colossus() {
        only(COLOSSUS, &["08", "09", "10", FIELD, MARKET, FOREST]);
    }

    #[test]
    fn feat_visiting_only_the_market_clears_only_the_market() {
        only(MARKET, &["25", FIELD, COLOSSUS, FOREST]);
    }

    #[test]
    fn feat_visiting_only_kokiri_forest_clears_only_kokiri_forest() {
        only(FOREST, &["18", FIELD, MARKET, COLOSSUS]);
    }

    #[test]
    fn feat_every_area_clears_by_its_own_visit_alone() {
        let Some(r) = real() else { return };
        for id in JOINS {
            let own: Vec<usize> = of(&r.was, id).iter().enumerate().filter(|(_, v)| **v == 255).map(|(i, _)| i).collect();
            assert!(!own.is_empty(), "{id}");
            assert!([FIELD, FOREST].iter().all(|p| own.iter().all(|i| of(&r.now, p)[*i] <= CLEAR)), "{id}");
        }
        for (id, _) in CLOUDS.into_iter().filter(|(id, _)| !JOINS.contains(id)) {
            let mine: Vec<usize> = heart(r, id);
            let (before, after): (Vec<u8>, Vec<u8>) = (fog(&r.was, &[id]), fog(&r.now, &[id]));
            let left: usize = mine.iter().filter(|i| after[**i] > CLEAR).count();
            eprintln!("{id}: {} texels, {left} still fogged", mine.len());
            assert!(!mine.is_empty() && left == 0, "{id}: {left} of {}", mine.len());
            assert!(id == FOREST || mine.iter().all(|i| before[*i] == 255), "{id}");
        }
    }

    #[test]
    fn feat_an_unvisited_map_has_no_gap_and_a_visited_one_no_fog_but_the_border() {
        let Some(r) = real() else { return };
        assert!(fog(&r.was, &[]).iter().all(|v| *v == 255));
        let least: Option<u8> = fog(&r.now, &[]).into_iter().min();
        eprintln!("thinnest fog {least:?}");
        assert!(least >= Some(SOLID), "{least:?}");
        let all: Vec<&str> = CLOUDS.iter().map(|(id, _)| *id).collect();
        assert_eq!(fog(&r.now, &all), of(&r.was, BORDER));
    }

    #[test]
    fn only_the_area_clouds_change_and_a_second_cut_is_refused() {
        let Some(r) = real() else { return };
        let ts: Vec<Tex> = bntx::parse(&r.old).unwrap();
        assert_eq!(ts, bntx::parse(&r.new).unwrap());
        assert_eq!(ts.iter().filter(|t| t.name.starts_with(PREFIX)).count(), CLOUDS.len() + 1);
        let mut spans: Vec<(usize, usize)> = CLOUDS.iter().map(|(id, _)| bntx::find(&ts, &format!("{PREFIX}{id}")).unwrap()).map(|t| (t.off, t.off + t.size)).collect();
        spans.sort();
        let mut from: usize = 0;
        for (a, b) in spans {
            assert!(r.old[from..a] == r.new[from..a]);
            assert!(r.old[a..b] != r.new[a..b]);
            from = b;
        }
        assert!(r.old[from..] == r.new[from..]);
        assert!(!drawn(&r.old) && drawn(&r.new));
        let logo: crate::title_logo::Patch = crate::title_logo::patch().unwrap();
        assert!(!crate::title_logo::ours(&r.old, &logo) && crate::title_logo::ours(&r.new, &logo));
        assert!(cut(&mut r.new.clone()).is_err());
    }

    #[test]
    fn a_cloud_is_solid_wherever_it_cuts_a_hole() {
        for v in 0..=255u8 {
            assert!(hole(v) == 0 || widened(v) == 255, "{v}");
            assert!(border_hole(v) == 0 || v >= BORDER_SOLID, "{v}");
        }
        assert_eq!((hole(255), border_hole(255)), (255, 255));
    }
}
