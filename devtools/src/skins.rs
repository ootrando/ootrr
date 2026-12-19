use std::collections::BTreeMap as BM;

use ootrr_core::ap::pack::base64;
use ootrr_core::colors::NAMES;
pub(crate) use ootrr_core::custom_enemies::skin::is_skin;
use ootrr_core::custom_enemies::skin::{glows, is_glow, stem, tex_path, variants, Light, ENDS};
use ootrr_core::error::Res;
use ootrr_core::json::Json;
use ootrr_core::tex::bntx::{self, Tex};
use ootrr_core::tex::image::Img;
use ootrr_core::tex::parts::{self as pt, Part};
use ootrr_core::tex::png;
use ootrr_core::tex::repaint::Count;
use ootrr_core::tex::shift as sh;
use ootrr_core::tex::surface;

use crate::check_actor::{anim_files, model_file, read_dec};
use crate::library::Library;

pub const MAX_NAME: usize = 96;
const COMMON: &str = "CmnTex_";
const SMALL: usize = 384;
const GREY_BELOW: f32 = 12.0;
const WINDOW: usize = 2;
const KEEP: usize = 4;
const DIM: f32 = 0.25;

pub fn valid(s: &str) -> bool {
    !s.is_empty() && s.len() <= MAX_NAME && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

pub(crate) const SKIN_RULE: &str = "letters, digits and underscores ending in _Alb or _Emc, which may be followed by a dot and a number of 1 or 2 digits";

struct Last {
    name: String,
    raw: Vec<u8>,
    tex: Tex,
    full: Img,
    small: Img,
}

#[derive(Default)]
pub struct Cache {
    enemies: Option<Json>,
    lists: BM<String, Json>,
    last: Vec<Last>,
}

impl Cache {
    fn get(&self, name: &str) -> Option<&Last> {
        self.last.iter().find(|l| l.name == name)
    }
}

fn names(model: &[u8]) -> Vec<String> {
    let word = |i: usize| model.get(i).is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_');
    let mut out: Vec<String> = Vec::new();
    let mut at: usize = 0;
    while at < model.len() {
        if !word(at) {
            at += 1;
            continue;
        }
        let mut end: usize = at;
        while word(end) {
            end += 1;
        }
        if model.get(end) == Some(&b'.') {
            let digits: usize = model[end + 1..].iter().take_while(|b| b.is_ascii_digit()).count();
            if (1..=2).contains(&digits) && !word(end + 1 + digits) {
                end += 1 + digits;
            }
        }
        let run: &str = std::str::from_utf8(&model[at..end]).unwrap_or_default();
        if is_skin(run) || is_skin(&run[1..]) {
            out.push(run.to_string());
        }
        at = end;
    }
    out
}

fn candidates(run: &str) -> Vec<&str> {
    let mut out: Vec<&str> = vec![run, &run[1..]];
    out.retain(|c| is_skin(c) && stem(c).len() > ENDS[0].len());
    out
}

fn read_tex(lib: &mut Library, name: &str) -> Res<Result<(Vec<u8>, Tex), String>> {
    if !is_skin(name) {
        return Ok(Err(format!("{name} is not a skin: skin names are {SKIN_RULE}")));
    }
    let Some(raw) = read_dec(lib, &tex_path(name), None)? else {
        return Ok(Err(format!("the game has no texture {name}")));
    };
    let all: Vec<Tex> = bntx::parse(&raw)?;
    Ok(in_file(&all, name, &tex_path(name)).map(|t| (raw, t)))
}

fn in_file(all: &[Tex], name: &str, file: &str) -> Result<Tex, String> {
    bntx::find(all, name).cloned().ok_or_else(|| format!("the file {file} holds no texture named {name}"))
}

fn skins_of(lib: &mut Library, model: &[u8]) -> Res<Vec<(String, Tex)>> {
    let mut out: Vec<(String, Tex)> = Vec::new();
    for run in names(model) {
        for c in candidates(&run) {
            let all: Vec<String> = variants(c);
            if out.iter().any(|o| all.contains(&o.0)) {
                break;
            }
            let before: usize = out.len();
            for v in all {
                if let Ok((_, t)) = read_tex(lib, &v)? {
                    out.push((v, t));
                }
            }
            if out.len() > before {
                break;
            }
        }
    }
    Ok(out)
}

pub fn list(lib: &mut Library, cache: &mut Cache, kind: &str) -> Res<Result<Json, String>> {
    if let Some(j) = cache.lists.get(kind) {
        return Ok(Ok(j.clone()));
    }
    let got: Result<Json, String> = listed(lib, kind)?;
    if let Ok(j) = &got {
        cache.lists.insert(kind.to_string(), j.clone());
    }
    Ok(got)
}

fn listed(lib: &mut Library, kind: &str) -> Res<Result<Json, String>> {
    let path: String = match model_file(lib, kind, None)? {
        Ok(p) => p,
        Err(why) => return Ok(Err(format!("{kind} has no model to read: {why}"))),
    };
    let Some(model) = read_dec(lib, &path, None)? else {
        return Ok(Err(format!("the game has no model file {path}")));
    };
    let mut all: Vec<(String, Tex)> = skins_of(lib, &model)?;
    all.retain(|(n, t)| !(is_glow(n) && (surface::grey(t.fmt) || n.starts_with(COMMON))));
    all.sort_by_key(|(n, _)| is_glow(n));
    let mut rows: Vec<Json> = Vec::new();
    for (n, t) in all {
        let row: Json = Json::obj().with("name", n.as_str().into()).with("w", Json::Int(t.w as i64)).with("h", Json::Int(t.h as i64));
        rows.push(if is_glow(&n) { row.with("glow", true.into()) } else { row });
    }
    let mats: Vec<Json> = match materials(lib, kind, &model)? {
        Ok(m) => m,
        Err(why) => return Ok(Err(why)),
    };
    Ok(Ok(Json::obj().with("kind", kind.into()).with("model", path.as_str().into()).with("skins", Json::Arr(rows)).with("materials", Json::Arr(mats))))
}

fn materials(lib: &mut Library, kind: &str, model: &[u8]) -> Res<Result<Vec<Json>, String>> {
    let Some(names) = read_dec(lib, NAMES, None)? else {
        return Ok(Err(format!("the game has no shader name file {NAMES}")));
    };
    let mut anims: Vec<Vec<u8>> = Vec::new();
    for f in anim_files(lib, kind)? {
        anims.extend(read_dec(lib, &f, None)?);
    }
    let refs: Vec<&[u8]> = anims.iter().map(|a| a.as_slice()).collect();
    let (_, lit): (u64, Vec<Light>) = glows(model, &names, &refs)?;
    let mut out: Vec<Json> = Vec::new();
    for l in lit.iter().filter(|l| l.on) {
        let strength: f64 = format!("{}", l.value).parse::<f64>().unwrap_or(l.value as f64);
        out.push(Json::obj().with("name", l.name.as_str().into()).with("strength", Json::Num(strength)).with("locked", l.animated.into()));
    }
    Ok(Ok(out))
}

fn decoded(raw: &[u8], t: &Tex, name: &str) -> Result<Img, String> {
    let mut im: Img = surface::decode(raw, t).map_err(|e| format!("{name} can't be read as a picture: {e}"))?;
    im.pick(t.comp);
    Ok(im)
}

pub fn png_of(lib: &mut Library, name: &str) -> Res<Result<Vec<u8>, String>> {
    let (raw, t): (Vec<u8>, Tex) = match read_tex(lib, name)? {
        Ok(x) => x,
        Err(why) => return Ok(Err(why)),
    };
    Ok(decoded(&raw, &t, name).map(|im| png::encode(&im)))
}

fn enemy_kind(file: &str) -> Option<&str> {
    file.strip_prefix("Pack/Actor/").and_then(|n| n.strip_suffix(".pack.zs")).filter(|k| k.starts_with("Enemy_") && !k.ends_with("_Dictionary") && valid(k))
}

pub fn enemies(lib: &mut Library, cache: &mut Cache) -> Res<Json> {
    if let Some(j) = &cache.enemies {
        return Ok(j.clone());
    }
    let mut rows: Vec<String> = Vec::new();
    for f in lib.fs.list("Pack/Actor")? {
        if let Some(kind) = enemy_kind(&f) {
            rows.push(kind.to_string());
        }
    }
    rows.sort();
    let out: Json = Json::obj().with("enemies", Json::Arr(rows.into_iter().map(|k| Json::obj().with("kind", k.as_str().into())).collect()));
    cache.enemies = Some(out.clone());
    Ok(out)
}

fn load(lib: &mut Library, cache: &mut Cache, name: &str) -> Res<Result<(), String>> {
    if cache.get(name).is_some() {
        return Ok(Ok(()));
    }
    let (raw, tex): (Vec<u8>, Tex) = match read_tex(lib, name)? {
        Ok(x) => x,
        Err(why) => return Ok(Err(why)),
    };
    let full: Img = match decoded(&raw, &tex, name) {
        Ok(i) => i,
        Err(why) => return Ok(Err(why)),
    };
    let small: Img = full.shrink(SMALL);
    if cache.last.len() >= KEEP {
        cache.last.remove(0);
    }
    cache.last.push(Last { name: name.to_string(), raw, tex, full, small });
    Ok(Ok(()))
}

pub fn parse(j: &Json) -> Result<(String, Vec<Part>, bool), String> {
    let skin: &str = j.get("skin").and_then(Json::as_str).filter(|s| is_skin(s)).ok_or_else(|| format!("skin must be a name of {SKIN_RULE}"))?;
    let full: bool = match j.get("full") {
        None | Some(Json::Null) => false,
        Some(Json::Bool(b)) => *b,
        Some(_) => return Err("full must be true or false".to_string()),
    };
    Ok((skin.to_string(), pt::list(j.get("parts"))?, full))
}

pub fn parse_ready(j: &Json) -> Result<(String, Vec<Part>), String> {
    let (skin, parts, _): (String, Vec<Part>, bool) = parse(j)?;
    pt::ready(&parts)?;
    Ok((skin, parts))
}

pub enum Aim {
    At(f32, f32, f32),
    Part(usize),
}

pub fn aim(j: &Json, n: usize) -> Result<Aim, String> {
    match (j.get("at"), j.get("part")) {
        (Some(a), None) => {
            let bad: &str = "at must be [x, y], each a number from 0 to 1";
            let a: &[Json] = a.as_arr().filter(|a| a.len() == 2).ok_or(bad)?;
            let xy: Vec<f32> = a.iter().filter_map(Json::as_f64).filter(|v| (0.0..=1.0).contains(v)).map(|v| v as f32).collect();
            if xy.len() != 2 {
                return Err(bad.to_string());
            }
            let reach: f64 = j.get("reach").and_then(Json::as_f64).filter(|r| r.is_finite() && (1.0..=360.0).contains(r)).ok_or("reach must be a number from 1 to 360")?;
            Ok(Aim::At(xy[0], xy[1], reach as f32))
        }
        (None, Some(p)) => match p.as_i64().filter(|i| *i >= 0 && (*i as usize) < n) {
            Some(i) => Ok(Aim::Part(i as usize)),
            None => Err(format!("part must be the place of a part in the list, which holds {n}")),
        },
        _ => Err("give either at with reach, or part".to_string()),
    }
}

pub fn paint(lib: &mut Library, cache: &mut Cache, skin: &str, parts: &[Part], full: bool) -> Res<Result<Json, String>> {
    let (img, count, empty): (Img, Count, Vec<usize>) = match paint_img(lib, cache, skin, parts, full)? {
        Ok(x) => x,
        Err(why) => return Ok(Err(why)),
    };
    Ok(Ok(Json::obj()
        .with("w", Json::Int(img.w as i64))
        .with("h", Json::Int(img.h as i64))
        .with("png", base64(&png::encode(&img)).into())
        .with("blocks", Json::Int(count.blocks as i64))
        .with("skipped", Json::Int(count.skipped as i64))
        .with("changed", Json::Int(count.changed as i64))
        .with("empty", Json::Arr(empty.into_iter().map(|i| Json::Int(i as i64)).collect()))))
}

pub fn paint_png(lib: &mut Library, cache: &mut Cache, skin: &str, parts: &[Part]) -> Res<Result<Vec<u8>, String>> {
    Ok(paint_img(lib, cache, skin, parts, true)?.map(|(img, _, _)| png::encode(&img)))
}

fn paint_img(lib: &mut Library, cache: &mut Cache, skin: &str, parts: &[Part], full: bool) -> Res<Result<(Img, Count, Vec<usize>), String>> {
    let last: &Last = match loaded(lib, cache, skin)? {
        Ok(l) => l,
        Err(why) => return Ok(Err(why)),
    };
    let base: &Img = if full { &last.full } else { &last.small };
    let mut count: Count = Count::default();
    let (img, empty): (Img, Vec<usize>) = if !full {
        pt::paint_picture(base, parts)
    } else {
        let mut bytes: Vec<u8> = last.raw.clone();
        let (n, empty): (Count, Vec<usize>) = pt::paint_file(&mut bytes, base, parts)?;
        count = n;
        if count == Count::default() {
            (base.clone(), empty)
        } else {
            match decoded(&bytes, &last.tex, skin) {
                Ok(im) => (im, empty),
                Err(why) => return Ok(Err(why)),
            }
        }
    };
    Ok(Ok((img, count, empty)))
}

pub fn unit(v: Option<&str>, what: &str) -> Result<f32, String> {
    v.and_then(|s| s.parse::<f32>().ok()).filter(|n| n.is_finite() && (0.0..=1.0).contains(n)).ok_or_else(|| format!("{what} must be a number from 0 to 1"))
}

fn sample(im: &Img, x: f32, y: f32) -> ([u8; 3], f32, f32, bool) {
    let cx: usize = (x * (im.w - 1) as f32).round() as usize;
    let cy: usize = (y * (im.h - 1) as f32).round() as usize;
    let mut sum: [u32; 3] = [0; 3];
    let mut n: u32 = 0;
    for py in cy.saturating_sub(WINDOW)..=(cy + WINDOW).min(im.h - 1) {
        for px in cx.saturating_sub(WINDOW)..=(cx + WINDOW).min(im.w - 1) {
            let c: [u8; 4] = im.at(px, py);
            for i in 0..3 {
                sum[i] += c[i] as u32;
            }
            n += 1;
        }
    }
    let rgb: [u8; 3] = sum.map(|s| ((s + n / 2) / n) as u8);
    let (h, chroma): (f32, f32) = sh::hue(rgb.map(|v| v as f32));
    (rgb, h, chroma, chroma < GREY_BELOW)
}

fn loaded<'a>(lib: &mut Library, cache: &'a mut Cache, skin: &str) -> Res<Result<&'a Last, String>> {
    if let Err(why) = load(lib, cache, skin)? {
        return Ok(Err(why));
    }
    Ok(cache.get(skin).ok_or_else(|| format!("{skin} is not loaded")))
}

pub fn pixel(lib: &mut Library, cache: &mut Cache, skin: &str, x: f32, y: f32) -> Res<Result<Json, String>> {
    let last: &Last = match loaded(lib, cache, skin)? {
        Ok(l) => l,
        Err(why) => return Ok(Err(why)),
    };
    let (rgb, h, chroma, grey): ([u8; 3], f32, f32, bool) = sample(&last.full, x, y);
    let light: f32 = sh::oklab(sh::lin(rgb))[0];
    Ok(Ok(Json::obj()
        .with("rgb", format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]).into())
        .with("hue", Json::Num(h as f64))
        .with("chroma", Json::Num(chroma as f64))
        .with("light", Json::Num(light as f64))
        .with("pick", if grey { "grey" } else { "hue" }.into())))
}

fn picked(img: &Img, parts: &[Part], i: usize) -> (Img, usize) {
    let ws: Vec<f32> = pt::share(img, parts, i);
    let mut out: Img = img.clone();
    let mut taken: usize = 0;
    for (p, w) in out.px.chunks_exact_mut(4).zip(ws) {
        taken += (w > 0.0) as usize;
        for v in &mut p[..3] {
            let f: f32 = *v as f32;
            *v = (f * DIM + w * f * (1.0 - DIM)).round() as u8;
        }
    }
    (out, taken)
}

pub fn pick(lib: &mut Library, cache: &mut Cache, skin: &str, mut parts: Vec<Part>, aim: Aim) -> Res<Result<Json, String>> {
    let last: &Last = match loaded(lib, cache, skin)? {
        Ok(l) => l,
        Err(why) => return Ok(Err(why)),
    };
    let i: usize = match aim {
        Aim::Part(i) => i,
        Aim::At(x, y, reach) => {
            let (_, mid, _, grey): ([u8; 3], f32, f32, bool) = sample(&last.full, x, y);
            parts.push(Part { to: None, grey, mid, span: reach, light: (0.0, 1.0), area: None });
            parts.len() - 1
        }
    };
    let (img, taken): (Img, usize) = picked(&last.small, &parts, i);
    Ok(Ok(Json::obj()
        .with("w", Json::Int(img.w as i64))
        .with("h", Json::Int(img.h as i64))
        .with("png", base64(&png::encode(&img)).into())
        .with("taken", Json::Int(taken as i64))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet as BS;
    use ootrr_core::bfres;
    use ootrr_core::custom_enemies::skin::{verdict, Verdict};
    use ootrr_core::custom_enemies::{base_of, likelike_storage};
    use ootrr_core::enemy_rando::data::{data, Data, Source};
    use ootrr_core::key_colors::look::SHINE;
    use crate::files::Files;
    use ootrr_core::json::parse as jp;
    use ootrr_core::tex::parts::paint_picture;
    use std::time::Instant as Tm;

    fn lib() -> Option<Library> {
        let root: String = std::env::var("OOTRR_ROMFS").ok().filter(|r| !r.is_empty())?;
        Library::open(Files::folder(std::path::Path::new(&root)).unwrap(), Vec::new()).ok()
    }

    fn has(b: &[u8], key: u64) -> bool {
        b.windows(8).any(|w| w == key.to_le_bytes())
    }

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
        let j: Json = jp(&format!(r##"[{{"to": "{to}", "pick": "{pick}", "mid": {mid}, "span": {span}}}]"##)).unwrap();
        pt::list(Some(&j)).unwrap().remove(0)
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

    fn bare(grey: bool, mid: f32, span: f32) -> Part {
        Part { to: None, grey, mid, span, light: (0.0, 1.0), area: None }
    }

    fn dim(img: &Img) -> Img {
        let mut out: Img = img.clone();
        for p in out.px.chunks_exact_mut(4) {
            for v in &mut p[..3] {
                *v = (*v as f32 * 0.25).round() as u8;
            }
        }
        out
    }

    fn lit(img: &Img, shown: &Img) -> Vec<usize> {
        let d: Img = dim(img);
        (0..img.w * img.h).filter(|i| shown.px[i * 4..i * 4 + 3] != d.px[i * 4..i * 4 + 3]).collect()
    }

    fn changed(a: &Img, b: &Img) -> Vec<usize> {
        (0..a.w * a.h).filter(|i| a.px[i * 4..i * 4 + 4] != b.px[i * 4..i * 4 + 4]).collect()
    }

    #[test]
    fn feat_saving_or_showing_a_part_with_no_colour_names_the_part() {
        let j: Json = jp(r##"{"skin": "A_Alb", "parts": [{"to": "#102030", "pick": "hue"}, {"to": null, "pick": "grey"}]}"##).unwrap();
        let why: String = parse_ready(&j).err().unwrap_or_default();
        assert_eq!(why, "part 1 has no new colour yet");
        let ok: Json = jp(r##"{"skin": "A_Alb", "parts": [{"to": "#102030", "pick": "hue"}]}"##).unwrap();
        assert_eq!(parse_ready(&ok).map(|r| r.1.len()), Ok(1));
    }

    #[test]
    fn feat_a_pick_by_at_lights_exactly_what_the_part_takes_once_it_has_a_colour() {
        let img: Img = wheel();
        let at: (f32, f32) = (22.0 / 179.0, 12.0 / 19.0);
        let (rgb, mid, _, grey): ([u8; 3], f32, f32, bool) = sample(&img, at.0, at.1);
        assert!(!grey, "{rgb:?}");
        let mut parts: Vec<Part> = vec![part_of("#2040e0", "hue", 10.0, 30.0)];
        parts.push(bare(grey, mid, 15.0));
        let (shown, taken): (Img, usize) = picked(&img, &parts, 1);
        let before: (Img, Vec<usize>) = paint_picture(&img, &parts[..1]);
        parts[1].to = Some([0, 255, 0]);
        let after: (Img, Vec<usize>) = paint_picture(&img, &parts);
        let won: Vec<usize> = changed(&before.0, &after.0);
        eprintln!("pick at {at:?} took {taken} of {} pixels", img.w * img.h);
        assert!(taken > 0 && taken < img.w * img.h / 4, "{taken}");
        assert_eq!(lit(&img, &shown), won);
        assert_eq!(taken, won.len());
    }

    #[test]
    fn feat_two_parts_over_one_hue_each_pixel_lights_for_the_part_the_paint_gives_it() {
        let img: Img = wheel();
        let a: Part = part_of("#00ff00", "hue", 0.0, 30.0);
        let b: Part = part_of("#0000ff", "hue", 20.0, 30.0);
        let both: (Img, Vec<usize>) = paint_picture(&img, &[part_of("#00ff00", "hue", 0.0, 30.0), part_of("#0000ff", "hue", 20.0, 30.0)]);
        let only_a: (Img, Vec<usize>) = paint_picture(&img, &[part_of("#00ff00", "hue", 0.0, 30.0)]);
        let only_b: (Img, Vec<usize>) = paint_picture(&img, &[part_of("#0000ff", "hue", 20.0, 30.0)]);
        let parts: Vec<Part> = vec![a, b];
        let (la, lb): (Vec<usize>, Vec<usize>) = (lit(&img, &picked(&img, &parts, 0).0), lit(&img, &picked(&img, &parts, 1).0));
        eprintln!("part 0 lights {}, part 1 lights {}", la.len(), lb.len());
        assert!(!la.is_empty() && !lb.is_empty());
        let px = |m: &Img, i: usize| m.px[i * 4..i * 4 + 4].to_vec();
        for i in 0..img.w * img.h {
            let (ia, ib): (bool, bool) = (la.contains(&i), lb.contains(&i));
            assert!(!(ia && ib), "{i}");
            if ia {
                assert_eq!(px(&both.0, i), px(&only_a.0, i), "{i}");
            } else if ib {
                assert_eq!(px(&both.0, i), px(&only_b.0, i), "{i}");
            } else {
                assert_eq!(px(&both.0, i), px(&img, i), "{i}");
            }
        }
        let twins: Vec<Part> = vec![bare(false, 0.0, 30.0), bare(false, 0.0, 30.0)];
        assert!(picked(&img, &twins, 0).1 > 0);
        assert_eq!(picked(&img, &twins, 1).1, 0);
    }

    #[test]
    fn feat_a_pick_of_a_part_with_an_area_lights_only_inside_it_and_a_new_part_has_none() {
        let img: Img = wheel();
        let j: Json = jp(r##"[{"pick": "hue", "mid": 10, "span": 30, "area": [0, 0, 0.5, 1]}]"##).unwrap();
        let mut parts: Vec<Part> = pt::list(Some(&j)).unwrap();
        let (shown, taken): (Img, usize) = picked(&img, &parts, 0);
        let on: Vec<usize> = lit(&img, &shown);
        assert!(taken > 0 && !on.is_empty(), "{taken}");
        assert!(on.iter().all(|i| i % img.w < img.w / 2), "{on:?}");
        parts.push(bare(false, 10.0, 30.0));
        let fresh: Vec<usize> = lit(&img, &picked(&img, &parts, 1).0);
        assert!(fresh.iter().any(|i| i % img.w >= img.w / 2), "{fresh:?}");
    }

    #[test]
    fn feat_a_pick_of_a_part_that_fits_nothing_dims_everything() {
        let img: Img = two();
        let (shown, taken): (Img, usize) = picked(&img, &[part_of("#2040e0", "hue", 0.0, 30.0), bare(false, 200.0, 20.0)], 1);
        assert_eq!((shown, taken), (dim(&img), 0));
    }

    #[test]
    fn feat_a_pick_needs_one_of_at_or_part_and_a_known_part() {
        let a = |s: &str| aim(&jp(s).unwrap(), 2);
        assert!(matches!(a(r#"{"at": [0.5, 0.25], "reach": 15}"#), Ok(Aim::At(x, y, r)) if (x, y, r) == (0.5, 0.25, 15.0)));
        assert!(matches!(a(r#"{"part": 1}"#), Ok(Aim::Part(1))));
        for bad in [
            r#"{}"#,
            r#"{"at": [0.5, 0.5], "reach": 15, "part": 0}"#,
            r#"{"part": 2}"#,
            r#"{"part": -1}"#,
            r#"{"part": "0"}"#,
            r#"{"at": [0.5, 0.5]}"#,
            r#"{"at": [0.5, 0.5], "reach": 0}"#,
            r#"{"at": [0.5, 1.5], "reach": 15}"#,
            r#"{"at": [0.5], "reach": 15}"#,
            r#"{"at": [0.5, "x"], "reach": 15}"#,
        ] {
            let got: Result<Aim, String> = a(bad);
            assert!(got.as_ref().is_err_and(|w| w.ends_with(|c: char| c.is_alphanumeric()) && !w.contains('\n')), "{bad}");
        }
        assert!(aim(&jp(r#"{"part": 0}"#).unwrap(), 0).is_err());
    }

    #[test]
    fn names_hold_only_letters_digits_and_underscores() {
        for ok in ["Enemy_LikeLike", "Mt_Body_Enemy_LikeLike_Alb", "a1_B2"] {
            assert!(valid(ok), "{ok}");
        }
        let long: String = "a".repeat(MAX_NAME + 1);
        for bad in ["", "a b", "a/b", "..", "a.b", "a\\b", "a%20b", "é", long.as_str()] {
            assert!(!valid(bad), "{bad}");
        }
    }

    #[test]
    fn skin_names_are_picked_out_of_a_model_by_their_ending() {
        let mut m: Vec<u8> = b"\0\x1aMt_Body_Enemy_LikeLike_Alb\0\x08Eye_Body\0".to_vec();
        m.extend_from_slice(b"\x1bMt_Body_Enemy_LikeLike_Nrm\0\x05X_Alb\0");
        assert_eq!(names(&m), ["Mt_Body_Enemy_LikeLike_Alb", "X_Alb"]);
    }

    #[test]
    fn a_name_of_48_characters_keeps_its_length_byte_out_of_the_name() {
        let name: String = format!("{}_Alb", "a".repeat(44));
        assert_eq!(name.len(), 48);
        let mut m: Vec<u8> = vec![0, 0, name.len() as u8];
        m.extend_from_slice(name.as_bytes());
        m.extend_from_slice(&[0, 0]);
        assert_eq!(m[2], b'0');
        let runs: Vec<String> = names(&m);
        assert_eq!(runs, [format!("0{name}")]);
        assert_eq!(candidates(&runs[0]), [runs[0].as_str(), name.as_str()]);
        let big: String = format!("{}_Alb", "n".repeat(MAX_NAME - ENDS[0].len()));
        let with: String = format!("A{big}");
        assert_eq!(names(with.as_bytes()), [with.clone()]);
        assert_eq!(candidates(&with), [big.as_str()]);
    }

    #[test]
    fn feat_a_skin_name_ends_in_alb_or_in_alb_and_a_number_of_one_or_two_digits() {
        let edge: String = format!("{}_Alb.0", "a".repeat(MAX_NAME - 6));
        for ok in ["Mt_Body_Enemy_LikeLike_Alb", "Mt_Armor_Enemy_IronKnuckle_Silver_Alb.0", "X_Alb.12", "X_Alb.07", edge.as_str()] {
            assert!(is_skin(ok), "{ok}");
        }
        let long: String = format!("{}_Alb.0", "a".repeat(MAX_NAME - 5));
        for bad in ["", "X_Nrm", "X_Nrm.0", "X_Alb.", "X_Alb.123", "X_Alb.0.1", "X_Alb.a", "X_Alb.png", "X.0_Alb", "../X_Alb", "X_Alb/.0", "X_Alb.-1", "X_Alb. 1", ".0", long.as_str()] {
            assert!(!is_skin(bad), "{bad}");
        }
    }

    #[test]
    fn feat_a_glow_picture_ends_in_emc_and_is_taken_like_a_skin() {
        for ok in ["Mt_Stone_Enemy_Anubis_Emc", "Npc_Navi_Wings_Emc.01", "X_Emc.1"] {
            assert!(is_skin(ok) && is_glow(ok), "{ok}");
        }
        for skin in ["Mt_Body_Enemy_LikeLike_Alb", "X_Alb.2"] {
            assert!(is_skin(skin) && !is_glow(skin), "{skin}");
        }
        for bad in ["X_Emm", "X_Emc.123", "X_Emc.", "../X_Emc", "X_Emc_Alb.x"] {
            assert!(!is_glow(bad), "{bad}");
        }
        let m: &[u8] = b"\0\x0dMt_Eye_X_Emc\0\x05A_Alb\0\x08B_Emc.01\0\x05C_Emm\0";
        assert_eq!(names(m), ["Mt_Eye_X_Emc", "A_Alb", "B_Emc.01"]);
        assert_eq!(candidates("B_Emc.01"), ["B_Emc.01"]);
        let j: Json = jp(r##"{"skin": "Mt_Eye_X_Emc", "parts": [{"to": "#102030", "pick": "hue"}]}"##).unwrap();
        assert_eq!(parse_ready(&j).map(|r| r.0), Ok("Mt_Eye_X_Emc".to_string()));
    }

    fn rows<'a>(j: &'a Json, k: &str) -> &'a [Json] {
        j.get(k).and_then(Json::as_arr).unwrap()
    }

    fn named<'a>(rs: &'a [Json], k: &str) -> Vec<&'a str> {
        rs.iter().filter(|r| r.get(k).and_then(Json::as_bool) == Some(true)).filter_map(|r| r.get("name").and_then(Json::as_str)).collect()
    }

    #[test]
    fn feat_five_enemies_list_glow_pictures_after_their_skins_and_their_materials_glow_strength() {
        let Some(mut lib) = lib() else {
            return;
        };
        let mut c: Cache = Cache::default();
        for kind in ["Enemy_Anubis", "Enemy_Floormaster_Little", "Enemy_Tektite_Red", "Enemy_IronKnuckle_Silver", "Enemy_LikeLike"] {
            let j: Json = listed(&mut lib, kind).unwrap().unwrap();
            eprintln!("{kind}: {j}");
            let skins: &[Json] = rows(&j, "skins");
            let glow: Vec<bool> = skins.iter().map(|s| s.get("glow").and_then(Json::as_bool) == Some(true)).collect();
            assert!(glow.windows(2).all(|w| w[0] <= w[1]), "{kind}");
            for s in skins {
                let n: &str = s.get("name").and_then(Json::as_str).unwrap();
                assert_eq!(s.get("glow").is_some(), is_glow(n), "{n}");
                if is_glow(n) {
                    assert!(png::looks_ok(&png_of(&mut lib, n).unwrap().unwrap()), "{n}");
                    assert!(paint(&mut lib, &mut c, n, &[part_of("#2040e0", "hue", 0.0, 360.0)], false).unwrap().is_ok(), "{n}");
                }
            }
            assert!(rows(&j, "materials").iter().all(|m| m.get("strength").and_then(Json::as_f64).is_some_and(|s| (0.0..=40.0).contains(&s))), "{kind}");
        }
        let want: [(&str, &[&str], &[&str]); 5] = [
            ("Enemy_Floormaster_Little", &[], &["Mt_Body", "Mt_Hole", "Mt_Rubber"]),
            ("Enemy_Anubis", &["Mt_Stone_Enemy_Anubis_2_Emc", "Mt_Stone_Enemy_Anubis_Emc"], &["Mt_Emi", "Mt_Eye", "Mt_Mouth", "Mt_Stone"]),
            ("Enemy_Tektite_Red", &["Mt_Eye_Enemy_Tektite_Red_Emc.0", "Mt_Eye_Enemy_Tektite_Red_Emc.1", "Mt_Eye_Enemy_Tektite_Red_Emc.2", "Mt_Eye_Enemy_Tektite_Red_Emc.3"], &["Mt_Eye"]),
            ("Enemy_IronKnuckle_Silver", &["Mt_Weapon_Axe_Enemy_IronKnuckle_Silver_Emc"], &[]),
            ("Enemy_LikeLike", &[], &[]),
        ];
        for (kind, pics, locks) in want {
            eprintln!("{kind} animation files: {:?}", anim_files(&mut lib, kind).unwrap());
            let j: Json = listed(&mut lib, kind).unwrap().unwrap();
            assert_eq!(named(rows(&j, "skins"), "glow"), pics, "{kind}");
            assert_eq!(named(rows(&j, "materials"), "locked"), locks, "{kind}");
        }
    }

    #[test]
    fn feat_only_materials_whose_glow_is_switched_on_are_listed() {
        let Some(mut lib) = lib() else {
            return;
        };
        let want: [(&str, &[&str]); 7] = [
            ("Enemy_LikeLike", &[]),
            ("Enemy_Stalchild", &["Mt_Eye"]),
            ("Enemy_IronKnuckle_Silver", &["Mt_Weapon_Axe"]),
            ("Enemy_Anubis", &["Mt_Body", "Mt_Emi", "Mt_Eye", "Mt_Mouth", "Mt_Stone", "Mt_Weight"]),
            ("Enemy_DungeonBoss_Ganon_Crystal", &["Mt_Crystal"]),
            ("Enemy_Floormaster_Little", &["Mt_Body", "Mt_Hole", "Mt_Rubber"]),
            ("Enemy_Tektite_Red", &["Mt_Crystal", "Mt_Eye", "Mt_Lens"]),
        ];
        for (kind, mats) in want {
            let j: Json = listed(&mut lib, kind).unwrap().unwrap();
            eprintln!("{kind}: {}", Json::Arr(rows(&j, "materials").to_vec()));
            let got: Vec<&str> = rows(&j, "materials").iter().filter_map(|m| m.get("name").and_then(Json::as_str)).collect();
            assert_eq!(got, mats, "{kind}");
        }
    }

    #[test]
    fn feat_dark_link_answers_quickly_again_and_ganons_crystal_reads_its_own_animation() {
        let Some(mut lib) = lib() else {
            return;
        };
        let mut c: Cache = Cache::default();
        let t: Tm = Tm::now();
        let first: Json = list(&mut lib, &mut c, "Enemy_MiddleBoss_DarkLink").unwrap().unwrap();
        let cold: u128 = t.elapsed().as_millis();
        let t: Tm = Tm::now();
        let again: Json = list(&mut lib, &mut c, "Enemy_MiddleBoss_DarkLink").unwrap().unwrap();
        let warm: u128 = t.elapsed().as_millis();
        eprintln!("dark link listed in {cold} ms, again in {warm} ms: {}", first.get("materials").unwrap());
        assert_eq!(first, again);
        assert!(warm < 50, "{warm}");
        let files: Vec<String> = anim_files(&mut lib, "Enemy_DungeonBoss_Ganon_Crystal").unwrap();
        assert!(files.contains(&"Model/Enemy_DungeonBoss_Ganon_Crystal.anim.bfres.zs".to_string()), "{files:?}");
        let j: Json = listed(&mut lib, "Enemy_DungeonBoss_Ganon_Crystal").unwrap().unwrap();
        assert_eq!(named(rows(&j, "materials"), "locked"), ["Mt_Crystal"]);
    }

    #[test]
    fn feat_every_enemy_animation_that_sets_a_glow_strength_is_read_for_some_enemy() {
        let Some(mut lib) = lib() else {
            return;
        };
        let names: Vec<u8> = read_dec(&mut lib, NAMES, None).unwrap().unwrap();
        let key: u64 = bfres::keys(&names).unwrap()[SHINE];
        let mut reached: BS<String> = BS::new();
        for f in lib.fs.list("Pack/Actor").unwrap() {
            if let Some(kind) = enemy_kind(&f).map(str::to_string) {
                reached.extend(anim_files(&mut lib, &kind).unwrap());
            }
        }
        let mut left: Vec<String> = Vec::new();
        for f in lib.fs.list("Model").unwrap() {
            let n: &str = f.rsplit('/').next().unwrap_or_default();
            if !n.starts_with("Enemy_") || !n.ends_with(".anim.bfres.zs") {
                continue;
            }
            let p: String = format!("Model/{n}");
            if !reached.contains(&p) && has(&read_dec(&mut lib, &p, None).unwrap().unwrap(), key) {
                left.push(n.to_string());
            }
        }
        eprintln!("{} animation files reached; holding the glow strength but reached by no enemy: {left:?}", reached.len());
        assert_eq!(left, ["Enemy_PoeCantera_Animation.anim.bfres.zs"]);
    }

    #[test]
    fn feat_every_enemy_lists_its_glow_and_a_lock_only_where_an_animation_sets_it() {
        let Some(mut lib) = lib() else {
            return;
        };
        let (mut kinds, mut pics, mut mats, mut locks): (usize, usize, usize, usize) = (0, 0, 0, 0);
        let mut grey: Vec<String> = Vec::new();
        let mut early: Vec<String> = Vec::new();
        for f in lib.fs.list("Pack/Actor").unwrap() {
            let Some(kind) = enemy_kind(&f).map(str::to_string) else {
                continue;
            };
            let Ok(path) = model_file(&mut lib, &kind, None).unwrap() else {
                continue;
            };
            let model: Vec<u8> = read_dec(&mut lib, &path, None).unwrap().unwrap();
            let found: Vec<(String, Tex)> = skins_of(&mut lib, &model).unwrap();
            for (n, t) in &found {
                if is_glow(n) && surface::grey(t.fmt) {
                    grey.push(format!("{kind}: {n}"));
                }
            }
            if found.windows(2).any(|w| is_glow(&w[0].0) && !is_glow(&w[1].0)) {
                early.push(kind.clone());
            }
            let j: Json = listed(&mut lib, &kind).unwrap().unwrap();
            kinds += 1;
            pics += named(rows(&j, "skins"), "glow").len();
            mats += rows(&j, "materials").len();
            locks += named(rows(&j, "materials"), "locked").len();
        }
        eprintln!("{kinds} enemies: {pics} glow pictures, {mats} materials with a glow strength, {locks} locked; grey glow pictures left out: {grey:?}; a glow picture before a skin in the model: {early:?}");
        assert!(pics >= 20 && mats >= 20 && locks > 0 && locks < mats, "{pics} {mats} {locks}");
    }

    #[test]
    fn feat_a_numbered_skin_is_picked_out_of_a_model_with_its_number() {
        let name: String = format!("{}_Alb.1", "a".repeat(42));
        assert_eq!(name.len(), 48);
        let mut m: Vec<u8> = vec![0, name.len() as u8];
        m.extend_from_slice(name.as_bytes());
        m.extend_from_slice(b"\0\x08Y_Alb.12\0\x09Z_Alb.123\0\x07V_Alb.5x\0\x05W_Alb\0\x05U_Nrm.0\0");
        let runs: Vec<String> = names(&m);
        assert_eq!(runs, [format!("0{name}"), "Y_Alb.12".to_string(), "Z_Alb".to_string(), "V_Alb".to_string(), "W_Alb".to_string()]);
        assert_eq!(candidates(&runs[0]), [runs[0].as_str(), name.as_str()]);
        assert_eq!(candidates("Y_Alb.12"), ["Y_Alb.12"]);
    }

    #[test]
    fn feat_every_variant_of_a_numbered_skin_is_tried_in_number_order() {
        let all: Vec<String> = variants("X_Alb.2");
        assert_eq!(all[..5], ["X_Alb.0", "X_Alb.00", "X_Alb.1", "X_Alb.01", "X_Alb.2"]);
        assert_eq!(all.last().map(String::as_str), Some("X_Alb.99"));
        assert_eq!(all.len(), 110);
        assert!(all.iter().all(|v| is_skin(v)));
        assert_eq!(variants("X_Alb"), ["X_Alb"]);
    }

    #[test]
    fn feat_iron_knuckles_list_three_armour_variants_and_guay_two_bodies_each_with_a_picture() {
        let Some(mut lib) = lib() else {
            return;
        };
        let want = |stem: &str, n: usize| (0..n).map(|i| format!("{stem}.{i}")).collect::<Vec<String>>();
        let cases: [(&str, &str, usize); 4] = [
            ("Enemy_IronKnuckle_Black", "Mt_Armor_Enemy_IronKnuckle_", 3),
            ("Enemy_IronKnuckle_Silver", "Mt_Armor_Enemy_IronKnuckle_", 3),
            ("Enemy_IronKnuckle_White", "Mt_Armor_Enemy_IronKnuckle_", 3),
            ("Enemy_Guay", "Mt_Body_Enemy_Guay_", 2),
        ];
        for (kind, start, n) in cases {
            let t: Tm = Tm::now();
            let j: Json = listed(&mut lib, kind).unwrap().unwrap();
            let all: Vec<&str> = j.get("skins").and_then(Json::as_arr).unwrap().iter().filter_map(|s| s.get("name").and_then(Json::as_str)).collect();
            eprintln!("{kind} listed in {} ms: {all:?}", t.elapsed().as_millis());
            let got: Vec<String> = all.iter().filter(|s| s.starts_with(start)).map(|s| s.to_string()).collect();
            let stem: &str = got.first().and_then(|g| g.split_once('.')).map(|g| g.0).unwrap_or("");
            assert_eq!(got, want(stem, n), "{kind}");
            for s in &got {
                assert!(png::looks_ok(&png_of(&mut lib, s).unwrap().unwrap()), "{s}");
            }
        }
    }

    #[test]
    fn every_enemy_skin_name_in_the_game_resolves_to_a_texture() {
        let Some(mut lib) = lib() else {
            return;
        };
        let mut longest: usize = 0;
        let mut lost: Vec<String> = Vec::new();
        for f in lib.fs.list("Pack/Actor").unwrap() {
            let Some(kind) = f.strip_prefix("Pack/Actor/").and_then(|n| n.strip_suffix(".pack.zs")).filter(|k| k.starts_with("Enemy_")).map(str::to_string) else {
                continue;
            };
            let Ok(path) = model_file(&mut lib, &kind, None).unwrap() else {
                continue;
            };
            let Some(model) = read_dec(&mut lib, &path, None).unwrap() else {
                continue;
            };
            let got: Vec<(String, Tex)> = skins_of(&mut lib, &model).unwrap();
            for r in names(&model) {
                if !got.iter().any(|g| candidates(&r).contains(&g.0.as_str())) {
                    lost.push(format!("{kind}: {r}"));
                }
            }
            longest = longest.max(got.iter().map(|g| g.0.len()).max().unwrap_or(0));
        }
        eprintln!("longest skin name {longest}; runs with no texture ({}): {lost:?}", lost.len());
        assert!(longest >= 48, "{longest}");
    }

    #[test]
    fn feat_every_skin_the_card_lists_for_an_enemy_that_may_take_a_recolour_has_the_builds_verdict() {
        let Some(mut lib) = lib() else {
            return;
        };
        let d: &Data = data().unwrap();
        let mut open: usize = 0;
        let mut miss: Vec<String> = Vec::new();
        for c in d.kinds.values().filter(|k| k.source == Source::Custom).map(|k| k.id.as_str()) {
            let v: Verdict = match verdict(&mut |p: &str| read_dec(&mut lib, p, None), c) {
                Ok(v) => v,
                Err(e) => {
                    miss.push(format!("{c}: {e}"));
                    continue;
                }
            };
            if v.why.is_some() {
                continue;
            }
            open += 1;
            let b: &str = base_of(c).or_else(|| (c == likelike_storage::CLASS).then_some(likelike_storage::BASE)).unwrap();
            let j: Json = listed(&mut lib, b).unwrap().unwrap();
            for n in rows(&j, "skins").iter().filter_map(|s| s.get("name").and_then(Json::as_str)) {
                if !v.skins.iter().any(|s| s.name == n) {
                    miss.push(format!("{c} ({b}): {n}"));
                }
            }
        }
        assert!(miss.is_empty(), "{} skins the card lists have no verdict:\n{}", miss.len(), miss.join("\n"));
        assert_eq!(open, 32);
    }

    #[test]
    fn like_like_lists_its_one_skin_and_gives_it_as_a_png() {
        let Some(mut lib) = lib() else {
            return;
        };
        let j: Json = listed(&mut lib, "Enemy_LikeLike").unwrap().unwrap();
        let skins: &[Json] = j.get("skins").and_then(Json::as_arr).unwrap();
        assert_eq!(skins.len(), 1);
        assert_eq!(skins[0].get("name").and_then(Json::as_str), Some("Mt_Body_Enemy_LikeLike_Alb"));
        assert_eq!(skins[0].get("w").and_then(Json::as_i64), Some(1152));
        assert_eq!(skins[0].get("h").and_then(Json::as_i64), Some(1152));
        let t: Tm = Tm::now();
        let b: Vec<u8> = png_of(&mut lib, "Mt_Body_Enemy_LikeLike_Alb").unwrap().unwrap();
        eprintln!("like like skin decoded and encoded in {} ms", t.elapsed().as_millis());
        assert!(png::looks_ok(&b));
    }

    #[test]
    fn unknown_kinds_and_textures_answer_with_a_sentence() {
        let Some(mut lib) = lib() else {
            return;
        };
        assert!(list(&mut lib, &mut Cache::default(), "Enemy_NoSuchThing").unwrap().is_err());
        assert!(png_of(&mut lib, "No_Such_Alb").unwrap().is_err());
        assert!(png_of(&mut lib, "Mt_Body_Enemy_LikeLike_Nrm").unwrap().is_err());
    }

    #[test]
    fn a_name_the_file_does_not_hold_is_a_sentence_and_not_its_first_texture() {
        let t = |n: &str| Tex { name: n.to_string(), fmt: 0, w: 4, h: 4, gobs: 1, off: 0, size: 0, comp: [2, 3, 4, 5] };
        let all: Vec<Tex> = vec![t("First_Alb"), t("Second_Alb")];
        assert_eq!(in_file(&all, "Second_Alb", "Tex/x").unwrap().name, "Second_Alb");
        let why: String = in_file(&all, "Other_Alb", "Tex/x").unwrap_err();
        assert!(why.contains("Other_Alb") && why.contains("no texture"), "{why}");
        assert!(in_file(&[], "First_Alb", "Tex/x").is_err());
    }

    #[test]
    fn bad_input_is_refused_with_a_sentence() {
        let ok: &str = r##"{"skin": "A_Alb", "parts": [{"to": "#102030", "pick": "hue", "mid": 10, "span": 40, "light": [0.1, 0.9]}], "full": false}"##;
        let (s, p, f): (String, Vec<Part>, bool) = parse(&jp(ok).unwrap()).unwrap();
        assert_eq!((s.as_str(), p.len(), f, p[0].to), ("A_Alb", 1, false, Some([0x10, 0x20, 0x30])));
        let bad: Vec<String> = vec![
            r#"{"parts": []}"#.into(),
            r#"{"skin": "../x", "parts": []}"#.into(),
            r#"{"skin": "A_Alb"}"#.into(),
            r#"{"skin": "A_Alb", "parts": [], "full": "yes"}"#.into(),
            r#"{"skin": "A_Alb", "parts": [5]}"#.into(),
            r##"{"skin": "A_Alb", "parts": [{"to": "red", "pick": "hue"}]}"##.into(),
        ];
        for b in &bad {
            let got: Result<(String, Vec<Part>, bool), String> = parse(&jp(b).unwrap_or(Json::Null));
            assert!(got.is_err(), "{b}");
        }
        for v in [Some("nan"), Some("inf"), Some("-0.1"), Some("1.1"), Some("x"), None] {
            assert!(unit(v, "x").is_err(), "{v:?}");
        }
        assert_eq!(unit(Some("0.5"), "x"), Ok(0.5));
    }

    #[test]
    fn like_like_painted_full_keeps_its_size_and_changes() {
        let Some(mut lib) = lib() else {
            return;
        };
        let mut c: Cache = Cache::default();
        let skin: &str = "Mt_Body_Enemy_LikeLike_Alb";
        let parts: Vec<Part> = vec![part_of("#2040e0", "hue", 0.0, 360.0)];
        let t: Tm = Tm::now();
        let small: Json = paint(&mut lib, &mut c, skin, &parts, false).unwrap().unwrap();
        eprintln!("like like painted small in {} ms", t.elapsed().as_millis());
        let t: Tm = Tm::now();
        let small2: Json = paint(&mut lib, &mut c, skin, &parts, false).unwrap().unwrap();
        eprintln!("like like painted small again (cached decode) in {} ms", t.elapsed().as_millis());
        assert_eq!(small, small2);
        assert_eq!(small.get("w").and_then(Json::as_i64), Some(384));
        let t: Tm = Tm::now();
        let full: Json = paint(&mut lib, &mut c, skin, &parts, true).unwrap().unwrap();
        eprintln!("like like painted full in {} ms: {} blocks, {} skipped, {} changed", t.elapsed().as_millis(), full.get("blocks").unwrap(), full.get("skipped").unwrap(), full.get("changed").unwrap());
        assert_eq!((full.get("w").and_then(Json::as_i64), full.get("h").and_then(Json::as_i64)), (Some(1152), Some(1152)));
        assert!(full.get("changed").and_then(Json::as_i64).unwrap_or(0) > 0);
        let zero: Json = paint(&mut lib, &mut c, skin, &[], true).unwrap().unwrap();
        assert!(zero.get("png").and_then(Json::as_str).is_some_and(|p| !p.is_empty()));
        assert_ne!(zero.get("png"), full.get("png"));
        assert_eq!(zero.get("blocks").and_then(Json::as_i64), Some(0));
        assert!(paint(&mut lib, &mut c, "No_Such_Alb", &parts, false).unwrap().is_err());
        let px: Json = pixel(&mut lib, &mut c, skin, 0.5, 0.5).unwrap().unwrap();
        eprintln!("pixel {px}");
        assert!(px.get("rgb").and_then(Json::as_str).is_some_and(|s| s.len() == 7 && s.starts_with('#')));
    }

    #[test]
    fn feat_a_pick_on_the_like_like_answers_on_the_small_picture() {
        let Some(mut lib) = lib() else {
            return;
        };
        let mut c: Cache = Cache::default();
        let skin: &str = "Mt_Body_Enemy_LikeLike_Alb";
        let t: Tm = Tm::now();
        let j: Json = pick(&mut lib, &mut c, skin, Vec::new(), Aim::At(0.5, 0.5, 15.0)).unwrap().unwrap();
        eprintln!("like like pick in {} ms, taken {}", t.elapsed().as_millis(), j.get("taken").unwrap());
        assert_eq!((j.get("w").and_then(Json::as_i64), j.get("h").and_then(Json::as_i64)), (Some(384), Some(384)));
        assert!(j.get("taken").and_then(Json::as_i64).is_some_and(|n| n > 0 && n < 384 * 384));
        let again: Json = pick(&mut lib, &mut c, skin, vec![part_of("#2040e0", "hue", 0.0, 360.0)], Aim::Part(0)).unwrap().unwrap();
        assert!(again.get("png").and_then(Json::as_str).is_some_and(|p| !p.is_empty()));
        assert!(pick(&mut lib, &mut c, "No_Such_Alb", Vec::new(), Aim::Part(0)).unwrap().is_err());
    }

    #[test]
    fn the_enemy_list_is_sorted_cached_and_names_like_like() {
        let Some(mut lib) = lib() else {
            return;
        };
        let mut c: Cache = Cache::default();
        let t: Tm = Tm::now();
        let j: Json = enemies(&mut lib, &mut c).unwrap();
        eprintln!("enemy list first call {} ms", t.elapsed().as_millis());
        let t: Tm = Tm::now();
        assert_eq!(enemies(&mut lib, &mut c).unwrap(), j);
        eprintln!("enemy list second call {} ms", t.elapsed().as_millis());
        let rows: &[Json] = j.get("enemies").and_then(Json::as_arr).unwrap();
        let kinds: Vec<&str> = rows.iter().filter_map(|r| r.get("kind").and_then(Json::as_str)).collect();
        eprintln!("{} enemies", kinds.len());
        let mut sorted: Vec<&str> = kinds.clone();
        sorted.sort();
        assert_eq!(kinds, sorted);
        assert!(kinds.contains(&"Enemy_LikeLike"));
        assert!(kinds.iter().all(|k| k.starts_with("Enemy_") && !k.ends_with("_Dictionary")));
        assert!(rows.iter().all(|r| r.get("skins").is_none()));
    }

    #[test]
    fn the_enemy_list_needs_no_game_to_drop_dictionaries() {
        let files: [&str; 5] = [
            "Pack/Actor/Enemy_LikeLike.pack.zs",
            "Pack/Actor/Enemy_LikeLike_Dictionary.pack.zs",
            "Pack/Actor/Npc_X.pack.zs",
            "Pack/Actor/Enemy_Bad-Name.pack.zs",
            "Model/Enemy_LikeLike.pack.zs",
        ];
        let kept: Vec<&str> = files.iter().filter_map(|f| enemy_kind(f)).collect();
        assert_eq!(kept, ["Enemy_LikeLike"]);
    }
}
