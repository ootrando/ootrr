use crate::error::{Error, Res};
use crate::json::Json;
use crate::tex::bntx::Tex;
use crate::tex::image::Img;
use crate::tex::repaint::{self as rp, Count};
use crate::tex::shift::Tint;
use crate::tex::surface;

pub const MAX_PARTS: usize = 8;
const HUE_CHROMA: (f32, f32) = (3.0, 12.0);
const GREY_CHROMA: (f32, f32) = (6.0, 18.0);

pub struct Part {
    pub to: Option<[u8; 3]>,
    pub grey: bool,
    pub mid: f32,
    pub span: f32,
    pub light: (f32, f32),
    pub area: Option<[f32; 4]>,
}

struct Fit {
    at: usize,
    tint: Tint,
    area: Option<[f32; 4]>,
}

fn number(j: &Json, k: &str, lo: f64, hi: f64, at: usize) -> Result<Option<f32>, String> {
    match j.get(k) {
        None | Some(Json::Null) => Ok(None),
        Some(v) => match v.as_f64().filter(|n| n.is_finite() && *n >= lo && *n <= hi) {
            Some(n) => Ok(Some(n as f32)),
            None => Err(format!("part {at}: {k} must be a number from {lo} to {hi}")),
        },
    }
}

fn hex(s: &str) -> Option<[u8; 3]> {
    let h: &str = s.strip_prefix('#')?;
    if h.len() != 6 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let v: u32 = u32::from_str_radix(h, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

fn part(j: &Json, at: usize) -> Result<Part, String> {
    if !matches!(j, Json::Obj(_)) {
        return Err(format!("part {at} must be an object"));
    }
    let to: Option<[u8; 3]> = match j.get("to") {
        None | Some(Json::Null) => None,
        Some(v) => Some(v.as_str().and_then(hex).ok_or_else(|| format!("part {at}: to must be a colour like #rrggbb"))?),
    };
    let grey: bool = match j.get("pick").and_then(Json::as_str) {
        Some("hue") => false,
        Some("grey") => true,
        _ => return Err(format!("part {at}: pick must be \"hue\" or \"grey\"")),
    };
    let mid: f32 = number(j, "mid", 0.0, 360.0, at)?.unwrap_or(0.0);
    let span: f32 = number(j, "span", 1.0, 360.0, at)?.unwrap_or(360.0);
    let light: (f32, f32) = match j.get("light") {
        None | Some(Json::Null) => (0.0, 1.0),
        Some(v) => {
            let bad: String = format!("part {at}: light must be [low, high] inside 0 to 1, low not above high");
            let a: &[Json] = v.as_arr().filter(|a| a.len() == 2).ok_or_else(|| bad.clone())?;
            let lo: f64 = a[0].as_f64().filter(|n| (0.0..=1.0).contains(n)).ok_or_else(|| bad.clone())?;
            let hi: f64 = a[1].as_f64().filter(|n| (0.0..=1.0).contains(n)).ok_or_else(|| bad.clone())?;
            if lo > hi {
                return Err(bad);
            }
            (lo as f32, hi as f32)
        }
    };
    let area: Option<[f32; 4]> = match j.get("area") {
        None | Some(Json::Null) => None,
        Some(v) => {
            let bad: String = format!("part {at}: area must be [left, top, right, bottom] inside 0 to 1, left below right and top below bottom");
            let a: Vec<f32> = v.as_arr().unwrap_or(&[]).iter().filter_map(Json::as_f64).filter(|n| (0.0..=1.0).contains(n)).map(|n| n as f32).collect();
            if v.as_arr().is_none_or(|r| r.len() != 4) || a.len() != 4 || a[0] >= a[2] || a[1] >= a[3] {
                return Err(bad);
            }
            Some([a[0], a[1], a[2], a[3]])
        }
    };
    Ok(Part { to, grey, mid, span, light, area })
}

fn holds(a: Option<[f32; 4]>, x: f32, y: f32) -> bool {
    a.is_none_or(|a| x >= a[0] && x < a[2] && y >= a[1] && y < a[3])
}

fn centre(i: usize, side: usize) -> f32 {
    (i as f32 + 0.5) / side as f32
}

fn inside(img: &Img, a: [f32; 4]) -> Img {
    let mut px: Vec<u8> = Vec::new();
    for y in 0..img.h {
        for x in 0..img.w {
            if holds(Some(a), centre(x, img.w), centre(y, img.h)) {
                px.extend_from_slice(&img.at(x, y));
            }
        }
    }
    Img { w: px.len() / 4, h: 1, px }
}

fn mask(ts: &[Fit], x: f32, y: f32) -> u32 {
    ts.iter().enumerate().filter(|(_, f)| holds(f.area, x, y)).fold(0, |m, (k, _)| m | 1u32.checked_shl(k as u32).unwrap_or(0))
}

pub fn list(j: Option<&Json>) -> Result<Vec<Part>, String> {
    let arr: &[Json] = j.and_then(Json::as_arr).ok_or("parts must be a list")?;
    if arr.len() > MAX_PARTS {
        return Err(format!("parts holds at most {MAX_PARTS} entries"));
    }
    let mut parts: Vec<Part> = Vec::new();
    for (i, p) in arr.iter().enumerate() {
        parts.push(part(p, i)?);
    }
    Ok(parts)
}

pub fn ready(parts: &[Part]) -> Result<(), String> {
    match parts.iter().position(|p| p.to.is_none()) {
        Some(i) => Err(format!("part {i} has no new colour yet")),
        None => Ok(()),
    }
}

fn tint_of(p: &Part) -> Tint {
    let t: Tint = Tint::new(p.to.unwrap_or_default());
    if p.grey { t.grey(GREY_CHROMA.0, GREY_CHROMA.1) } else { t.band(p.mid, p.span).chroma(HUE_CHROMA.0, HUE_CHROMA.1) }.light(p.light.0, p.light.1)
}

fn fits(parts: &[Part], img: &Img, pick: bool) -> (Vec<Fit>, Vec<usize>) {
    let mut ts: Vec<Fit> = Vec::new();
    let mut empty: Vec<usize> = Vec::new();
    for (i, p) in parts.iter().enumerate().filter(|(_, p)| pick || p.to.is_some()) {
        let got: Option<Tint> = match p.area {
            Some(a) => tint_of(p).fit(&inside(img, a)),
            None => tint_of(p).fit(img),
        };
        match got {
            Some(tint) => ts.push(Fit { at: i, tint, area: p.area }),
            None => empty.push(i),
        }
    }
    (ts, empty)
}

fn winner(ts: &[Fit], c: [u8; 3], m: u32) -> Option<(usize, f32)> {
    let mut best: Option<(usize, f32)> = None;
    for (k, f) in ts.iter().enumerate() {
        if f.area.is_some() && m & 1u32.checked_shl(k as u32).unwrap_or(0) == 0 {
            continue;
        }
        let w: f32 = f.tint.weight(c);
        if w > 0.0 && best.is_none_or(|b| w > b.1) {
            best = Some((k, w));
        }
    }
    best
}

fn map(ts: &[Fit], c: [u8; 3], m: u32) -> [u8; 3] {
    match winner(ts, c, m) {
        Some((k, _)) => ts[k].tint.rgb(c),
        None => c,
    }
}

fn each(img: &Img, ts: &[Fit], mut f: impl FnMut(&[u8], u32)) {
    for (i, p) in img.px.chunks_exact(4).enumerate() {
        f(p, mask(ts, centre(i % img.w, img.w), centre(i / img.w, img.h)));
    }
}

pub fn paint_picture(base: &Img, parts: &[Part]) -> (Img, Vec<usize>) {
    let (ts, empty): (Vec<Fit>, Vec<usize>) = fits(parts, base, false);
    if ts.is_empty() {
        return (base.clone(), empty);
    }
    let mut px: Vec<u8> = Vec::with_capacity(base.px.len());
    each(base, &ts, |p, m| {
        px.extend_from_slice(&map(&ts, [p[0], p[1], p[2]], m));
        px.push(p[3]);
    });
    (Img { w: base.w, h: base.h, px }, empty)
}

pub fn paint_file(bytes: &mut [u8], base: &Img, parts: &[Part]) -> Res<(Count, Vec<usize>)> {
    let (ts, empty): (Vec<Fit>, Vec<usize>) = fits(parts, base, false);
    if ts.is_empty() {
        return Ok((Count::default(), empty));
    }
    if ts.iter().all(|f| f.area.is_none()) {
        return Ok((rp::repaint(bytes, &|c| map(&ts, c, 0))?, empty));
    }
    if ts.len() > MAX_PARTS {
        return Err(Error::Msg(format!("at most {MAX_PARTS} parts paint a texture")));
    }
    Ok((rp::repaint_in(bytes, &|x, y| mask(&ts, x, y) as u8, &|c, m| map(&ts, c, m as u32))?, empty))
}

pub fn blockless(t: &Tex, parts: &[Part]) -> Res<Vec<usize>> {
    let (cw, ch): (usize, usize) = surface::kind(t.fmt).ok_or_else(|| Error::Msg(format!("texture {} has format {:#x}, which cannot be recoloured", t.name, t.fmt)))?.cell();
    let xs: Vec<f32> = (0..t.w.div_ceil(cw)).map(|b| rp::mid(b, cw, t.w)).collect();
    let ys: Vec<f32> = (0..t.h.div_ceil(ch)).map(|b| rp::mid(b, ch, t.h)).collect();
    Ok(parts.iter().enumerate().filter(|(_, p)| p.area.is_some() && !ys.iter().any(|y| xs.iter().any(|x| holds(p.area, *x, *y)))).map(|(i, _)| i).collect())
}

pub fn share(img: &Img, parts: &[Part], i: usize) -> Vec<f32> {
    let (ts, _): (Vec<Fit>, Vec<usize>) = fits(parts, img, true);
    let me: Option<usize> = ts.iter().position(|t| t.at == i);
    let mut out: Vec<f32> = Vec::with_capacity(img.w * img.h);
    each(img, &ts, |p, m| {
        out.push(match (me, winner(&ts, [p[0], p[1], p[2]], m)) {
            (Some(me), Some((k, w))) if k == me => w,
            _ => 0.0,
        })
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::parse as jp;

    fn two() -> Img {
        let mut a: Img = Img::new(8, 4);
        for y in 0..4 {
            for x in 0..8 {
                let c: [u8; 4] = if x < 4 { [180, 30, 30, 255] } else { [200, 160, 40, 255] };
                a.put(x, y, c);
            }
        }
        a
    }

    fn part_of(to: &str, pick: &str, mid: f64, span: f64) -> Part {
        let j: Json = jp(&format!(r##"{{"to": "{to}", "pick": "{pick}", "mid": {mid}, "span": {span}}}"##)).unwrap();
        part(&j, 0).unwrap()
    }

    fn wheel() -> Img {
        let mut a: Img = Img::new(180, 20);
        for y in 0..20 {
            for x in 0..180 {
                let h: f32 = (x / 5) as f32 * 10.0;
                let v: f32 = 120.0 + (y / 5) as f32 * 40.0;
                let f = |n: f32| {
                    let k: f32 = (n + h / 60.0) % 6.0;
                    v - v * 0.8 * k.min(4.0 - k).clamp(0.0, 1.0)
                };
                a.put(x, y, [f(5.0) as u8, f(3.0) as u8, f(1.0) as u8, 255]);
            }
        }
        a
    }

    #[test]
    fn feat_a_part_with_no_colour_paints_nothing_and_empty_keeps_list_places() {
        let img: Img = two();
        let j: Json = jp(r##"[{"pick": "hue", "mid": 0, "span": 30}, {"to": null, "pick": "hue"}, {"to": "#2040e0", "pick": "hue", "mid": 0, "span": 30}, {"to": "#2040e0", "pick": "hue", "mid": 200, "span": 20}]"##).unwrap();
        let parts: Vec<Part> = list(Some(&j)).unwrap();
        assert_eq!(parts.iter().map(|p| p.to.is_some()).collect::<Vec<bool>>(), [false, false, true, true]);
        let (out, empty): (Img, Vec<usize>) = paint_picture(&img, &parts);
        let (only, _): (Img, Vec<usize>) = paint_picture(&img, &[part_of("#2040e0", "hue", 0.0, 30.0)]);
        assert_eq!(empty, [3]);
        assert_eq!(out, only);
        assert_ne!(out, img);
        assert_eq!(ready(&parts), Err("part 0 has no new colour yet".to_string()));
        assert_eq!(ready(&parts[2..]), Ok(()));
    }

    #[test]
    fn feat_paint_bytes_with_every_part_coloured_are_unchanged() {
        let img: Img = wheel();
        let parts: Vec<Part> = vec![part_of("#00ff00", "hue", 0.0, 30.0), part_of("#0000ff", "hue", 0.0, 30.0), part_of("#ff00ff", "hue", 120.0, 60.0)];
        let ts: Vec<Tint> = parts.iter().filter_map(|p| tint_of(p).fit(&img)).collect();
        assert_eq!(ts.len(), 3);
        let mut want: Img = img.clone();
        for p in want.px.chunks_exact_mut(4) {
            let c: [u8; 3] = [p[0], p[1], p[2]];
            let mut best: Option<(f32, usize)> = None;
            for (i, t) in ts.iter().enumerate() {
                let w: f32 = t.weight(c);
                if w > 0.0 && best.is_none_or(|b| w > b.0) {
                    best = Some((w, i));
                }
            }
            p[..3].copy_from_slice(&best.map_or(c, |b| ts[b.1].rgb(c)));
        }
        assert_ne!(want, img);
        assert_eq!(paint_picture(&img, &parts).0, want);
    }

    #[test]
    fn a_red_part_turns_blue_and_the_gold_stays_exactly_as_it_was() {
        let img: Img = two();
        let red: Part = part_of("#2040e0", "hue", 0.0, 30.0);
        let (out, empty): (Img, Vec<usize>) = paint_picture(&img, &[red]);
        assert!(empty.is_empty());
        for y in 0..4 {
            for x in 0..8 {
                let (was, now): ([u8; 4], [u8; 4]) = (img.at(x, y), out.at(x, y));
                if x < 4 {
                    assert!(now[2] > now[0] + 60 && now[2] > now[1], "{now:?}");
                } else {
                    assert_eq!(now, was);
                }
                assert_eq!(now[3], was[3]);
            }
        }
    }

    #[test]
    fn two_parts_do_not_feed_each_other() {
        let img: Img = two();
        let red: Part = part_of("#2040e0", "hue", 0.0, 30.0);
        let gold: Part = part_of("#e02020", "hue", 45.0, 30.0);
        let (both, empty): (Img, Vec<usize>) = paint_picture(&img, &[red, gold]);
        assert!(empty.is_empty());
        let (a, b): ([u8; 4], [u8; 4]) = (both.at(0, 0), both.at(7, 0));
        assert!(a[2] > a[0] + 60, "red turned blue and stayed blue {a:?}");
        assert!(b[0] > b[2] + 60 && b[0] > b[1], "gold turned red and was not turned again {b:?}");
        let only: (Img, Vec<usize>) = paint_picture(&img, &[part_of("#2040e0", "hue", 0.0, 30.0)]);
        assert_eq!(both.at(0, 0), only.0.at(0, 0));
        let back: (Img, Vec<usize>) = paint_picture(&img, &[part_of("#e02020", "hue", 45.0, 30.0), part_of("#2040e0", "hue", 0.0, 30.0)]);
        assert!(back.1.is_empty());
        let (c, d): ([u8; 4], [u8; 4]) = (back.0.at(7, 0), back.0.at(0, 0));
        assert!(c[0] > c[2] + 60 && c[0] > c[1], "gold turned red and was not turned again {c:?}");
        assert!(d[2] > d[0] + 60, "red turned blue and stayed blue {d:?}");
        assert_eq!(back.0, both);
    }

    #[test]
    fn a_part_that_fits_nothing_is_named_and_leaves_the_picture() {
        let img: Img = two();
        let (out, empty): (Img, Vec<usize>) = paint_picture(&img, &[part_of("#2040e0", "hue", 200.0, 20.0), part_of("#ffffff", "grey", 0.0, 360.0)]);
        assert_eq!(empty, [0, 1]);
        assert_eq!(out, img);
    }

    #[test]
    fn zero_parts_is_the_original() {
        let img: Img = two();
        let (out, empty): (Img, Vec<usize>) = paint_picture(&img, &[]);
        assert_eq!((out, empty), (img, Vec::new()));
    }

    #[test]
    fn bad_parts_are_refused_with_a_sentence() {
        let ok: Vec<Part> = list(Some(&jp(r##"[{"to": "#102030", "pick": "hue", "mid": 10, "span": 40, "light": [0.1, 0.9]}]"##).unwrap())).unwrap();
        assert_eq!((ok.len(), ok[0].to, ok[0].light), (1, Some([0x10, 0x20, 0x30]), (0.1, 0.9)));
        let nine: String = format!("[{}]", vec![r##"{"to": "#000000", "pick": "grey"}"##; MAX_PARTS + 1].join(","));
        let bad: Vec<String> = vec![
            nine,
            "{}".into(),
            "[5]".into(),
            r##"[{"to": "red", "pick": "hue"}]"##.into(),
            r##"[{"to": "#12345", "pick": "hue"}]"##.into(),
            r##"[{"to": "#12345g", "pick": "hue"}]"##.into(),
            r##"[{"to": "#123456", "pick": "both"}]"##.into(),
            r##"[{"to": "#123456"}]"##.into(),
            r##"[{"to": "#123456", "pick": "hue", "mid": 400}]"##.into(),
            r##"[{"to": "#123456", "pick": "hue", "mid": -1}]"##.into(),
            r##"[{"to": "#123456", "pick": "hue", "span": 0}]"##.into(),
            r##"[{"to": "#123456", "pick": "hue", "span": 1e999}]"##.into(),
            r##"[{"to": "#123456", "pick": "hue", "mid": "5"}]"##.into(),
            r##"[{"to": "#123456", "pick": "hue", "light": [0.9, 0.1]}]"##.into(),
            r##"[{"to": "#123456", "pick": "hue", "light": [0, 2]}]"##.into(),
            r##"[{"to": "#123456", "pick": "hue", "light": [0.5]}]"##.into(),
        ];
        for b in &bad {
            let got: Result<Vec<Part>, String> = list(jp(b).ok().as_ref());
            assert!(got.as_ref().is_err_and(|w| !w.contains('\n')), "{b}");
        }
        assert!(list(None).is_err());
    }

    fn with_area(area: &str) -> Result<Vec<Part>, String> {
        list(Some(&jp(&format!(r##"[{{"to": "#2040e0", "pick": "hue", "mid": 0, "span": 30, "area": {area}}}]"##)).unwrap()))
    }

    #[test]
    fn feat_an_area_is_left_top_right_bottom_from_0_to_1_and_a_bad_one_names_its_part() {
        assert_eq!(with_area("[0.1, 0.2, 0.5, 0.6]").unwrap()[0].area, Some([0.1, 0.2, 0.5, 0.6]));
        assert_eq!(with_area("[0, 0, 1, 1]").unwrap()[0].area, Some([0.0, 0.0, 1.0, 1.0]));
        assert_eq!(with_area("null").unwrap()[0].area, None);
        for bad in ["[0.5, 0, 0.5, 1]", "[0.6, 0, 0.4, 1]", "[0, 0.6, 1, 0.4]", "[0, 0, 1]", "[0, 0, 1, 1, 0]", "[0, 0, 1, 1.5]", "[-0.1, 0, 1, 1]", "[0, 0, 1, \"1\"]", "\"all\"", "{}"] {
            let why: String = with_area(bad).err().unwrap_or_default();
            assert!(why.starts_with("part 0: area must be"), "{bad}: {why}");
        }
    }

    #[test]
    fn feat_a_part_whose_area_holds_no_block_centre_is_named_even_when_it_holds_pixel_centres() {
        let t: Tex = Tex { name: "A".to_string(), fmt: crate::tex::bntx::ASTC_4X4_SRGB, w: 6, h: 8, gobs: 0, off: 0, size: 0, comp: [2, 3, 4, 5] };
        let mut parts: Vec<Part> = with_area("[0.5, 0, 0.7, 1]").unwrap();
        parts.extend(with_area("[0.8, 0.2, 0.9, 0.3]").unwrap());
        parts.extend(with_area("null").unwrap());
        assert_eq!(blockless(&t, &parts).unwrap(), vec![0]);
        assert!(holds(parts[0].area, centre(3, 6), 0.5));
        let odd: Tex = Tex { fmt: 0x1d01, ..t };
        assert!(blockless(&odd, &parts).is_err());
    }

    fn reds() -> Img {
        let mut a: Img = Img::new(16, 8);
        for y in 0..8 {
            for x in 0..16 {
                a.put(x, y, [150 + (x * 4) as u8, 30, 30 + y as u8, 255]);
            }
        }
        a
    }

    #[test]
    fn feat_a_part_with_an_area_paints_and_lights_only_the_pixels_inside_it() {
        let img: Img = reds();
        let parts: Vec<Part> = with_area("[0, 0, 0.5, 0.5]").unwrap();
        let (out, empty): (Img, Vec<usize>) = paint_picture(&img, &parts);
        assert!(empty.is_empty());
        let lit: Vec<f32> = share(&img, &parts, 0);
        for y in 0..8 {
            for x in 0..16 {
                let (inner, i): (bool, usize) = (x < 8 && y < 4, y * 16 + x);
                assert_eq!(out.at(x, y) != img.at(x, y), inner, "{x} {y}");
                assert_eq!(lit[i] > 0.0, inner, "{x} {y}");
            }
        }
        let whole: (Img, Vec<usize>) = paint_picture(&img, &with_area("[0, 0, 1, 1]").unwrap());
        assert_eq!(whole, paint_picture(&img, &with_area("null").unwrap()));
        assert_ne!(whole.0, img);
    }

    fn red_block(bx: usize, by: usize) -> [u8; 4] {
        [150 + (bx * 4) as u8, 30, 30 + by as u8, 255]
    }

    #[test]
    fn feat_a_full_paint_with_an_area_changes_only_the_blocks_inside_it() {
        use crate::tex::bntx::{self, Level, Tex, fixture};
        let old: Vec<u8> = fixture::chain(&[fixture::Fake { name: "A", fmt: bntx::ASTC_4X4_SRGB, w: 64, h: 48, layout: 0, comp: [2, 3, 4, 5], rgba: red_block }], 2);
        let (t, ls): (Tex, Vec<Level>) = bntx::levels(&old, 0).unwrap();
        let base: Img = crate::tex::surface::decode(&old, &t).unwrap();
        let mut b: Vec<u8> = old.clone();
        let (n, empty): (Count, Vec<usize>) = paint_file(&mut b, &base, &with_area("[0, 0, 0.5, 0.5]").unwrap()).unwrap();
        assert!(empty.is_empty() && n.changed > 0, "{n:?}");
        for (k, l) in ls.iter().enumerate() {
            let at: Tex = Tex { off: l.off, w: l.w, h: l.h, gobs: l.gobs, ..t.clone() };
            let (was, now): (Img, Img) = (crate::tex::surface::decode(&old, &at).unwrap(), crate::tex::surface::decode(&b, &at).unwrap());
            let mut moved: usize = 0;
            for y in 0..l.h {
                for x in 0..l.w {
                    let inner: bool = x < l.w / 2 && y < l.h / 2;
                    assert!(inner || was.at(x, y) == now.at(x, y), "level {k} ({x}, {y})");
                    moved += (was.at(x, y) != now.at(x, y)) as usize;
                }
            }
            assert!(moved > 0, "level {k}");
        }
    }

    #[test]
    fn feat_a_full_paint_with_more_than_eight_parts_with_areas_is_refused_and_writes_nothing() {
        use crate::tex::bntx::{self, Tex, fixture};
        let old: Vec<u8> = fixture::chain(&[fixture::Fake { name: "A", fmt: bntx::ASTC_4X4_SRGB, w: 64, h: 48, layout: 0, comp: [2, 3, 4, 5], rgba: red_block }], 2);
        let t: Tex = bntx::parse(&old).unwrap().remove(0);
        let base: Img = crate::tex::surface::decode(&old, &t).unwrap();
        let parts: Vec<Part> = (0..MAX_PARTS + 1).map(|_| Part { to: Some([32, 64, 224]), grey: false, mid: 0.0, span: 30.0, light: (0.0, 1.0), area: Some([0.0, 0.0, 0.5, 0.5]) }).collect();
        let mut b: Vec<u8> = old.clone();
        let why: String = paint_file(&mut b, &base, &parts).unwrap_err().to_string();
        assert!(why.contains(&format!("at most {MAX_PARTS} parts")), "{why}");
        assert!(b == old);
    }

    fn fitted(img: &Img, parts: &[Part]) -> Tint {
        fits(parts, img, false).0.remove(0).tint
    }

    #[test]
    fn feat_the_same_red_outside_the_box_does_not_move_the_fitted_range() {
        let mut a: Img = reds();
        let mut b: Img = reds();
        for y in 0..8 {
            for x in 8..16 {
                a.put(x, y, [250, 90, 80, 255]);
                b.put(x, y, [110, 5, 10, 255]);
            }
        }
        let boxed: Vec<Part> = with_area("[0, 0, 0.5, 1]").unwrap();
        let whole: Vec<Part> = with_area("null").unwrap();
        assert_eq!(fitted(&a, &boxed), fitted(&b, &boxed));
        assert_eq!(fitted(&a, &boxed), fitted(&reds(), &boxed));
        assert_ne!(fitted(&a, &whole), fitted(&b, &whole));
    }

    #[test]
    fn feat_the_same_red_outside_the_box_does_not_move_the_fitted_range_on_the_like_like() {
        let Some(raw) = crate::tex::bntx::game::file("Tex/Mt_Body_Enemy_LikeLike_Alb.bntx.zs") else {
            return;
        };
        let t: crate::tex::bntx::Tex = crate::tex::bntx::parse(&raw).unwrap().remove(0);
        let img: Img = crate::tex::surface::decode(&raw, &t).unwrap();
        let mut red: Img = img.clone();
        for y in 0..img.h {
            for x in 0..img.w {
                if !holds(Some([0.2, 0.2, 0.5, 0.5]), centre(x, img.w), centre(y, img.h)) {
                    red.put(x, y, [220, 20, 20, 255]);
                }
            }
        }
        let all = |a: &str| list(Some(&jp(&format!(r##"[{{"to": "#2040e0", "pick": "hue", "span": 360, "area": {a}}}]"##)).unwrap())).unwrap();
        let (boxed, whole): (Vec<Part>, Vec<Part>) = (all("[0.2, 0.2, 0.5, 0.5]"), all("null"));
        let (was, now): (Tint, Tint) = (fitted(&img, &boxed), fitted(&red, &boxed));
        eprintln!("like like, boxed: from {} chroma {} before, from {} chroma {} with red outside", was.from, was.chroma, now.from, now.chroma);
        assert_eq!(was, now);
        assert_ne!(fitted(&img, &whole), fitted(&red, &whole));
    }
}
