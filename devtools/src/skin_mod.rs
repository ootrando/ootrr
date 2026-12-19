use std::collections::BTreeMap as BM;
use std::fs;
use std::io::ErrorKind as Ek;
use std::path::{Path as P, PathBuf as PB};
use std::sync::{Mutex, MutexGuard, PoisonError};

use ootrr_core::custom_enemies::skin::file::{self as sf, Recolour, FORMAT};
use ootrr_core::custom_enemies::skin::{self as sk, Verdict, LOOK, NOT, PLAIN};
use ootrr_core::json::{self, Json};
use ootrr_web::body;
use ootrr_web::error::{Fail, Hr};

use crate::check_actor::read_dec;
use crate::library::Library;
use crate::records::{self as rs, close_of, hash, skip, string_end, Kind};
use crate::skin_recipes as sr;

pub const FILE: &str = "custom_enemy_skins.json";
const KIND: Kind = Kind { noun: "recolour", plural: "custom enemy skins", keyed: true, custom: "", fresh: "" };
const IN: &str = "    ";
const SHUT: &str = "  ";

#[derive(Default)]
pub struct Cache {
    verdicts: BM<String, Verdict>,
}

struct Item {
    id: String,
    at: usize,
    val: usize,
    end: usize,
}

struct Doc {
    text: String,
    nl: &'static str,
    open: usize,
    close: usize,
    items: Vec<Item>,
}

fn read(f: &P) -> Hr<Option<String>> {
    match fs::read_to_string(f) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == Ek::NotFound => Ok(None),
        Err(e) => Err(Fail::new(500, &format!("{} could not be read: {e}", f.display()))),
    }
}

fn value_end(b: &[u8], i: usize) -> Option<usize> {
    match b.get(i)? {
        b'{' | b'[' => close_of(b, i),
        b'"' => string_end(b, i),
        _ => b[i..].iter().position(|c| matches!(*c, b',' | b'}' | b']') || c.is_ascii_whitespace()).map(|n| i + n),
    }
}

fn members(t: &str, open: usize) -> Result<(usize, Vec<Item>), String> {
    let b: &[u8] = t.as_bytes();
    let mut out: Vec<Item> = Vec::new();
    let mut i: usize = skip(b, open + 1);
    if b.get(i) == Some(&b'}') {
        return Ok((i, out));
    }
    loop {
        let ke: usize = (b.get(i) == Some(&b'"')).then(|| string_end(b, i)).flatten().ok_or_else(|| format!("byte {i} starts no name"))?;
        let id: String = json::parse(&t[i..ke]).ok().and_then(|k| k.as_str().map(str::to_string)).ok_or_else(|| format!("the name at byte {i} cannot be read"))?;
        let colon: usize = skip(b, ke);
        if b.get(colon) != Some(&b':') {
            return Err(format!("byte {colon} is not the : after a name"));
        }
        let val: usize = skip(b, colon + 1);
        let end: usize = value_end(b, val).ok_or_else(|| format!("the value at byte {val} never ends"))?;
        out.push(Item { id, at: i, val, end });
        i = skip(b, end);
        match b.get(i) {
            Some(b',') => i = skip(b, i + 1),
            Some(b'}') => return Ok((i, out)),
            _ => return Err(format!("byte {i} is neither , nor }}")),
        }
    }
}

fn load(text: String) -> Result<Doc, String> {
    let b: &[u8] = text.as_bytes();
    let top: usize = skip(b, if text.starts_with('\u{feff}') { 3 } else { 0 });
    if b.get(top) != Some(&b'{') {
        return Err("it does not hold an object".to_string());
    }
    let (_, fields): (usize, Vec<Item>) = members(&text, top)?;
    let open: usize = fields.iter().find(|f| f.id == "enemies").map(|f| f.val).filter(|o| b.get(*o) == Some(&b'{')).ok_or("it has no enemies object")?;
    let (close, items): (usize, Vec<Item>) = members(&text, open)?;
    let nl: &'static str = if text.contains("\r\n") { "\r\n" } else { "\n" };
    Ok(Doc { text, nl, open, close, items })
}

fn fresh(nl: &str) -> String {
    format!("{{{nl}{SHUT}\"format\": {FORMAT},{nl}{SHUT}\"enemies\": {{}}{nl}}}{nl}")
}

fn entry_of(recipe: &Json) -> Json {
    let mut e: Json = Json::obj().with("name", recipe.get("name").cloned().unwrap_or(Json::Null));
    for k in ["skins", "glow"] {
        if let Some(v) = recipe.get(k).filter(|v| v.as_obj().is_some_and(|o| !o.is_empty())) {
            e.put(k, v.clone());
        }
    }
    e
}

fn entry_text(class: &str, e: &Json, nl: &str) -> String {
    format!("{}: {}", Json::Str(class.to_string()), sr::recipe_text(e).trim_start()).replace('\n', nl)
}

fn set(d: &Doc, k: Option<usize>, new: &str) -> String {
    let t: &str = &d.text;
    match (k, d.items.last()) {
        (Some(k), _) => [&t[..d.items[k].at], new, &t[d.items[k].end..]].concat(),
        (None, Some(l)) => [&t[..l.end], ",", d.nl, IN, new, &t[l.end..]].concat(),
        (None, None) => [&t[..=d.open], d.nl, IN, new, d.nl, SHUT, &t[d.close..]].concat(),
    }
}

fn cut(d: &Doc, k: usize) -> String {
    let t: &str = &d.text;
    let (a, b): (usize, usize) = match (d.items.len(), k) {
        (1, _) => (d.open + 1, d.close),
        (_, 0) => (d.items[0].at, d.items[1].at),
        _ => (d.items[k - 1].end, d.items[k].end),
    };
    [&t[..a], &t[b..]].concat()
}

fn canon(j: Option<&Json>) -> Json {
    match j {
        None => Json::obj(),
        Some(Json::Int(n)) => Json::Num(*n as f64),
        Some(Json::Arr(a)) => Json::Arr(a.iter().map(|x| canon(Some(x))).collect()),
        Some(Json::Obj(m)) => {
            let mut v: Vec<(String, Json)> = m.iter().map(|(k, x)| (k.clone(), canon(Some(x)))).collect();
            v.sort_by(|a, b| a.0.cmp(&b.0));
            Json::Obj(v)
        }
        Some(x) => x.clone(),
    }
}

fn saved(e: &Json, recipes: &[Json]) -> &'static str {
    let name: Option<&str> = e.get("name").and_then(Json::as_str);
    match recipes.iter().find(|r| r.get("name").and_then(Json::as_str) == name) {
        None => "gone",
        Some(r) if ["skins", "glow"].iter().all(|k| canon(e.get(k)) == canon(r.get(k))) => "same",
        Some(_) => "newer",
    }
}

pub fn list(data: &P, recipes: &P) -> Hr<Json> {
    let text: Option<String> = read(&data.join(FILE))?;
    let all: Json = sr::list(recipes)?;
    let kept: &[Json] = all.get("recipes").and_then(Json::as_arr).unwrap_or(&[]);
    let problem: Option<String> = match &text {
        None => Some(format!("The folder has no {FILE} yet: Use in the mod makes it.")),
        Some(t) => sf::parse(t).err().map(|e| e.to_string()),
    };
    let doc: Option<Json> = text.as_deref().and_then(|t| json::parse(t).ok());
    let es: &[(String, Json)] = doc.as_ref().and_then(|d| d.get("enemies")).and_then(Json::as_obj).unwrap_or(&[]);
    let in_mod: Vec<Json> = es
        .iter()
        .map(|(c, e)| Json::obj().with("enemy", c.as_str().into()).with("name", e.get("name").cloned().unwrap_or(Json::Null)).with("saved", saved(e, kept).into()))
        .collect();
    Ok(Json::obj()
        .with("folder", Json::Str(crate::gs::shown(data)))
        .with("file", FILE.into())
        .with("version", hash(text.as_deref().unwrap_or("").as_bytes()).into())
        .with("problem", problem.map_or(Json::Null, Json::Str))
        .with("in_mod", Json::Arr(in_mod)))
}

fn verdict_of(lib: &mut Library, c: &mut Cache, class: &str) -> Verdict {
    if let Some(v) = c.verdicts.get(class) {
        return v.clone();
    }
    let v: Verdict = sk::verdict(&mut |p: &str| read_dec(lib, p, None), class).unwrap_or_else(|e| Verdict { class: class.to_string(), why: Some(e.to_string()), skins: Vec::new(), glow: Vec::new() });
    c.verdicts.insert(class.to_string(), v.clone());
    v
}

fn one(class: &str, recipe: &Json) -> Result<Recolour, String> {
    let e: Json = Json::obj().with(class, entry_of(recipe));
    let t: String = Json::obj().with("format", Json::Int(FORMAT)).with("enemies", e).to_string();
    sf::parse(&t).map_err(|e| e.to_string())?.pop().ok_or_else(|| format!("{class} got no entry"))
}

fn names(recipe: &Json, k: &str) -> Vec<String> {
    recipe.get(k).and_then(Json::as_obj).map(|o| o.iter().map(|x| x.0.clone()).collect()).unwrap_or_default()
}

pub fn enemies(lib: &mut Library, c: &mut Cache, recipe: &Json, listed: &Json) -> Json {
    let (skins, glow): (Vec<String>, Vec<String>) = (names(recipe, "skins"), names(recipe, "glow"));
    let made_on: Option<&str> = recipe.get("enemy").and_then(Json::as_str);
    let wearing: &[Json] = listed.get("in_mod").and_then(Json::as_arr).unwrap_or(&[]);
    let mut out: Vec<Json> = Vec::new();
    for class in PLAIN.iter().chain(LOOK.iter()).copied().chain(NOT.iter().map(|n| n.0)) {
        let v: Verdict = verdict_of(lib, c, class);
        let hit: bool = v.skins.iter().any(|s| skins.contains(&s.name)) || v.glow.iter().any(|g| glow.contains(&g.name)) || (made_on.is_some() && sk::base(class) == made_on);
        if !hit {
            continue;
        }
        let why: Option<String> = match v.why {
            Some(w) => Some(w),
            None => one(class, recipe).and_then(|r| sk::check(&r, &v.skins, &v.glow).map_err(|e| e.to_string())).err(),
        };
        let has: Json = wearing.iter().find(|w| w.get("enemy").and_then(Json::as_str) == Some(class)).and_then(|w| w.get("name").cloned()).unwrap_or(Json::Null);
        out.push(Json::obj().with("enemy", class.into()).with("has", has).with("why", why.map_or(Json::Null, Json::Str)));
    }
    Json::Arr(out)
}

pub fn fits(lib: &mut Library, c: &mut Cache, r: &Recolour) -> Result<(), String> {
    let v: Verdict = verdict_of(lib, c, &r.class);
    if let Some(w) = v.why {
        return Err(w);
    }
    let s = |e: ootrr_core::error::Error| e.to_string();
    sk::check(r, &v.skins, &v.glow).map_err(s)?;
    let code: String = sk::code(&r.class).map_err(s)?;
    for (t, parts) in &r.skins {
        let raw: Vec<u8> = read_dec(lib, &sk::tex_path(t), None).map_err(s)?.ok_or_else(|| format!("the game has no texture {t}"))?;
        sk::paint(&r.class, t, &sk::renamed(t, &code).map_err(s)?, &raw, parts).map_err(s)?;
    }
    Ok(())
}

fn stale() -> Fail {
    Fail::new(409, &format!("{FILE} changed since you read it. Reload and try again."))
}

pub fn post(data: &P, recipes: &P, j: &Json, placing: &Mutex<()>, fit: &mut dyn FnMut(&Recolour) -> Hr<()>) -> Hr<Json> {
    let op: &str = body::text(j, "op")?;
    let class: &str = body::text(j, "enemy")?;
    let version: &str = body::text(j, "version")?;
    let picked: Option<(&str, Json)> = match op {
        "use" => {
            let name: &str = body::text(j, "recipe")?;
            let recipe: Json = sr::find(recipes, name)?;
            fit(&one(class, &recipe).map_err(|w| Fail::new(422, &w))?)?;
            Some((name, entry_of(&recipe)))
        }
        "take_out" => None,
        _ => return Err(Fail::bad("op must be use or take_out")),
    };
    let _g: MutexGuard<()> = placing.lock().unwrap_or_else(PoisonError::into_inner);
    let f: PB = data.join(FILE);
    let on_disk: Option<String> = read(&f)?;
    if hash(on_disk.as_deref().unwrap_or("").as_bytes()) != version {
        return Err(stale());
    }
    let d: Doc = load(on_disk.unwrap_or_else(|| fresh("\n"))).map_err(|w| Fail::new(422, &format!("{FILE} cannot be changed: {w}.")))?;
    let k: Option<usize> = d.items.iter().position(|x| x.id == class);
    let new: String = match picked {
        Some((name, e)) => {
            if entry_of(&sr::find(recipes, name)?) != e {
                return Err(stale());
            }
            if let Some(k) = k
                && !sr::replace_of(j)?
            {
                let now: Json = json::parse(&d.text[d.items[k].val..d.items[k].end]).unwrap_or(Json::Null);
                let old: &str = now.get("name").and_then(Json::as_str).unwrap_or("");
                return Err(Fail::new(409, &format!("{class} wears {old:?} in the mod. Replace it with {name:?}?")));
            }
            let t: String = set(&d, k, &entry_text(class, &e, d.nl));
            sf::parse(&t).map_err(|x| Fail::new(422, &x.to_string()))?;
            t
        }
        None => {
            let t: String = cut(&d, k.ok_or_else(|| Fail::new(404, &format!("{class} wears no recolour in the mod.")))?);
            json::parse(&t).map_err(|e| Fail::new(422, &format!("{FILE} cannot be changed: {e}.")))?;
            t
        }
    };
    rs::save(&f, &KIND, &new)?;
    list(data, recipes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration as Du, Instant as Tm};
    use json::parse as jp;
    use crate::files::Files;

    const LEEVER: &str = "\"Enemy_C_Leever\": {\"name\": \"Sand\",   \"glow\": {\"Mt_Body\": 2}}";
    const POE: &str = "\"Enemy_C_PoeBig\": {\r\n      \"name\": \"Ghost\", \"skins\": {\"Mt_Body_Enemy_Poe_Big_Alb\": [{\"to\": \"#102030\", \"pick\": \"grey\"}]}\r\n    }";
    const BLUE: &str = r##"{"to": "#2040e0", "pick": "hue", "mid": 0, "span": 360}"##;
    const DULL: &str = r##"{"to": "#2040e0", "pick": "hue", "mid": 0, "span": 360, "light": [1, 1]}"##;
    const ANUBIS: &str = "Mt_Body_Enemy_Anubis_Alb";

    fn start() -> String {
        format!("{{\r\n  \"format\": 1,\r\n  \"enemies\": {{\r\n    {LEEVER},\r\n    {POE}\r\n  }}\r\n}}\r\n")
    }

    fn dirs(n: &str) -> (PB, PB) {
        let base: PB = std::env::temp_dir().join(format!("ootrr-skin-mod-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("repo").join("data")).unwrap();
        (base.join("repo").join("data"), sr::path(&base.join("mk")))
    }

    fn keep(recipes: &P, name: &str, skins: &str, glow: &str) {
        let body: String = format!(r#"{{"op":"save","replace":true,"recipe":{{"name":"{name}","enemy":"Enemy_Anubis","skins":{{{skins}}},"glow":{{{glow}}}}}}}"#);
        sr::post(recipes, &jp(&body).unwrap()).unwrap();
    }

    fn version(data: &P, recipes: &P) -> String {
        list(data, recipes).unwrap().get("version").and_then(Json::as_str).unwrap().to_string()
    }

    fn ask(data: &P, recipes: &P, body: &str, fit: &mut dyn FnMut(&Recolour) -> Hr<()>) -> Result<Json, (u16, String)> {
        let v: String = version(data, recipes);
        let b: String = body.replace("$V", &v);
        post(data, recipes, &jp(&b).unwrap(), &Mutex::new(()), fit).map_err(|f| (f.status, f.msg))
    }

    fn crlf_only(t: &str) -> bool {
        !t.replace("\r\n", "").contains('\n')
    }

    fn any(_: &Recolour) -> Hr<()> {
        Ok(())
    }

    fn on_disk(data: &P) -> String {
        fs::read_to_string(data.join(FILE)).unwrap()
    }

    fn states(j: &Json) -> Vec<(String, String, String)> {
        let s = |e: &Json, k: &str| e.get(k).and_then(Json::as_str).unwrap_or("").to_string();
        j.get("in_mod").and_then(Json::as_arr).unwrap().iter().map(|e| (s(e, "enemy"), s(e, "name"), s(e, "saved"))).collect()
    }

    fn lib() -> Option<Library> {
        let root: String = std::env::var("OOTRR_ROMFS").ok().filter(|r| !r.is_empty())?;
        Library::open(Files::folder(P::new(&root)).unwrap(), Vec::new()).ok()
    }

    #[test]
    fn feat_in_the_mod_says_whether_the_saved_recolour_is_the_same_newer_or_gone() {
        let (data, recipes): (PB, PB) = dirs("saved");
        let lost: String = start().replace(POE, &format!("{POE},\r\n    \"Enemy_C_Stalchild\": {{\"name\": \"Lost\", \"glow\": {{\"Mt_Body\": 1.5}}}}"));
        fs::write(data.join(FILE), &lost).unwrap();
        keep(&recipes, "Sand", "", r#""Mt_Body": 2.0"#);
        keep(&recipes, "Ghost", r##""Mt_Body_Enemy_Poe_Big_Alb": [{"to": "#102031", "pick": "grey"}]"##, "");
        let got: Vec<(String, String, String)> = states(&list(&data, &recipes).unwrap());
        let want: Vec<(String, String, String)> = [("Enemy_C_Leever", "Sand", "same"), ("Enemy_C_PoeBig", "Ghost", "newer"), ("Enemy_C_Stalchild", "Lost", "gone")].iter().map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string())).collect();
        assert_eq!(got, want);
        assert_eq!(on_disk(&data), lost);
    }

    #[test]
    fn feat_a_folder_without_the_file_or_with_one_the_build_refuses_is_said_in_one_sentence() {
        let (data, recipes): (PB, PB) = dirs("missing");
        let none: Json = list(&data, &recipes).unwrap();
        println!("{none}");
        assert_eq!(none.get("folder").and_then(Json::as_str), Some(crate::gs::shown(&data).as_str()));
        assert!(none.get("problem").and_then(Json::as_str).is_some_and(|p| p.contains(FILE)), "{none}");
        assert_eq!(states(&none), Vec::new());
        fs::write(data.join(FILE), "{\"format\": 2, \"enemies\": {}}").unwrap();
        let bad: Json = list(&data, &recipes).unwrap();
        println!("{bad}");
        assert_eq!(bad.get("problem").and_then(Json::as_str), Some("custom enemy skins: the file is not of format 1, the only one this build reads"));
        fs::remove_file(data.join(FILE)).unwrap();
        keep(&recipes, "Moss", &format!("\"{ANUBIS}\": [{BLUE}]"), "");
        ask(&data, &recipes, r#"{"op":"use","recipe":"Moss","enemy":"Enemy_C_Anubis","version":"$V"}"#, &mut any).unwrap();
        let made: Vec<Recolour> = sf::parse(&on_disk(&data)).unwrap();
        assert_eq!(made.iter().map(|r| (r.class.as_str(), r.name.as_str())).collect::<Vec<_>>(), vec![("Enemy_C_Anubis", "Moss")]);
        assert!(list(&data, &recipes).unwrap().get("problem") == Some(&Json::Null));
    }

    #[test]
    fn feat_use_replace_update_and_take_out_keep_the_other_entries_byte_for_byte() {
        let (data, recipes): (PB, PB) = dirs("use");
        fs::write(data.join(FILE), start()).unwrap();
        keep(&recipes, "Moss", &format!("\"{ANUBIS}\": [{BLUE}]"), "");
        keep(&recipes, "Rust", "", r#""Mt_Weight": 4.0"#);
        let others = |t: &str| t.contains(LEEVER) && t.contains(POE) && sf::parse(t).is_ok();
        let wears = |t: &str| sf::parse(t).unwrap().into_iter().find(|r| r.class == "Enemy_C_Anubis").map(|r| r.name);
        let used: Json = ask(&data, &recipes, r#"{"op":"use","recipe":"Moss","enemy":"Enemy_C_Anubis","version":"$V"}"#, &mut any).unwrap();
        println!("{used}\n{}", on_disk(&data));
        assert!(others(&on_disk(&data)) && wears(&on_disk(&data)).as_deref() == Some("Moss"));
        let before: String = on_disk(&data);
        let asked: Result<Json, (u16, String)> = ask(&data, &recipes, r#"{"op":"use","recipe":"Rust","enemy":"Enemy_C_Anubis","version":"$V"}"#, &mut any);
        println!("{asked:?}");
        assert_eq!(asked, Err((409, "Enemy_C_Anubis wears \"Moss\" in the mod. Replace it with \"Rust\"?".to_string())));
        assert_eq!(on_disk(&data), before);
        ask(&data, &recipes, r#"{"op":"use","recipe":"Rust","enemy":"Enemy_C_Anubis","replace":true,"version":"$V"}"#, &mut any).unwrap();
        assert!(others(&on_disk(&data)) && wears(&on_disk(&data)).as_deref() == Some("Rust"));
        keep(&recipes, "Rust", "", r#""Mt_Weight": 5.0"#);
        assert!(states(&list(&data, &recipes).unwrap()).contains(&("Enemy_C_Anubis".to_string(), "Rust".to_string(), "newer".to_string())));
        ask(&data, &recipes, r#"{"op":"use","recipe":"Rust","enemy":"Enemy_C_Anubis","replace":true,"version":"$V"}"#, &mut any).unwrap();
        assert!(others(&on_disk(&data)));
        assert!(states(&list(&data, &recipes).unwrap()).contains(&("Enemy_C_Anubis".to_string(), "Rust".to_string(), "same".to_string())));
        assert_eq!(sf::parse(&on_disk(&data)).unwrap().iter().find(|r| r.class == "Enemy_C_Anubis").unwrap().glow, vec![("Mt_Weight".to_string(), 5.0)]);
        ask(&data, &recipes, r#"{"op":"take_out","enemy":"Enemy_C_Anubis","version":"$V"}"#, &mut any).unwrap();
        assert_eq!(on_disk(&data), start());
        ask(&data, &recipes, r#"{"op":"take_out","enemy":"Enemy_C_Leever","version":"$V"}"#, &mut any).unwrap();
        assert_eq!(on_disk(&data), start().replace(&format!("{LEEVER},\r\n    "), ""));
        keep(&recipes, "Ghost", "", r#""Mt_Body": 1.0"#);
        let kept: String = on_disk(&data);
        sr::post(&recipes, &jp(r#"{"op":"remove","name":"Ghost"}"#).unwrap()).unwrap();
        assert_eq!(on_disk(&data), kept);
    }

    #[test]
    fn feat_each_refusal_names_its_reason_and_writes_nothing() {
        let (data, recipes): (PB, PB) = dirs("refuse");
        fs::write(data.join(FILE), start()).unwrap();
        keep(&recipes, "Moss", &format!("\"{ANUBIS}\": [{BLUE}]"), "");
        let long: String = "L".repeat(sf::NAME_LEN + 1);
        keep(&recipes, &long, &format!("\"{ANUBIS}\": [{BLUE}]"), "");
        let too_long: String = format!(r#"{{"op":"use","recipe":"{long}","enemy":"Enemy_C_Anubis","version":"$V"}}"#);
        let no_fit: &mut dyn FnMut(&Recolour) -> Hr<()> = &mut |r: &Recolour| -> Hr<()> { Err(Fail::new(422, &format!("{} cannot", r.class))) };
        let refused = |got: Result<Json, (u16, String)>, status: u16, says: &str| {
            println!("{got:?}");
            assert!(matches!(&got, Err((s, m)) if *s == status && m.contains(says)), "{got:?}");
            assert_eq!(on_disk(&data), start(), "{says}");
        };
        refused(post(&data, &recipes, &jp(r#"{"op":"use","recipe":"Moss","enemy":"Enemy_C_Anubis","version":"0"}"#).unwrap(), &Mutex::new(()), &mut any).map_err(|f| (f.status, f.msg)), 409, "changed since you read it");
        refused(ask(&data, &recipes, r#"{"op":"use","recipe":"Nope","enemy":"Enemy_C_Anubis","version":"$V"}"#, &mut any), 404, "Nope");
        refused(ask(&data, &recipes, r#"{"op":"take_out","enemy":"Enemy_C_Anubis","version":"$V"}"#, &mut any), 404, "Enemy_C_Anubis wears no recolour");
        refused(ask(&data, &recipes, r#"{"op":"use","recipe":"Moss","enemy":"Enemy_C_DarkLink","version":"$V"}"#, &mut any), 422, "custom enemy skins: Enemy_C_DarkLink cannot take a recolour: it wears the skins of Link.");
        refused(ask(&data, &recipes, r#"{"op":"use","recipe":"Moss","enemy":"Enemy_C_Anubis","version":"$V"}"#, no_fit), 422, "Enemy_C_Anubis cannot");
        refused(ask(&data, &recipes, &too_long, &mut any), 422, "custom enemy skins: Enemy_C_Anubis: the name must be at most 40 characters with no control character.");
        refused(ask(&data, &recipes, r#"{"op":"paint","enemy":"Enemy_C_Anubis","version":"$V"}"#, &mut any), 400, "op must be");
        fs::write(data.join(FILE), "{\"format\": 1, \"enemies\": {\"Enemy_C_Leever\": {\"name\": \"Sand\"}}}").unwrap();
        let got: Result<Json, (u16, String)> = ask(&data, &recipes, r#"{"op":"use","recipe":"Moss","enemy":"Enemy_C_Anubis","version":"$V"}"#, &mut any);
        println!("{got:?}");
        assert_eq!(got, Err((422, "custom enemy skins: Enemy_C_Leever: the entry changes no skin and no glow.".to_string())));
    }

    #[test]
    fn bug_a_save_made_while_the_game_check_runs_stands_and_the_use_is_refused_as_stale() {
        let (data, recipes): (PB, PB) = dirs("during");
        fs::write(data.join(FILE), start()).unwrap();
        keep(&recipes, "Moss", &format!("\"{ANUBIS}\": [{BLUE}]"), "");
        let m: Mutex<()> = Mutex::new(());
        let other: String = start().replace(&format!("{LEEVER},\r\n    "), "");
        let body = |v: String| jp(&format!(r#"{{"op":"use","recipe":"Moss","enemy":"Enemy_C_Anubis","version":"{v}"}}"#)).unwrap();
        let mut free: Vec<bool> = Vec::new();
        let first: Json = body(version(&data, &recipes));
        let mut saves = |_: &Recolour| -> Hr<()> {
            free.push(m.try_lock().is_ok());
            fs::write(data.join(FILE), &other).unwrap();
            Ok(())
        };
        let got: Result<Json, (u16, String)> = post(&data, &recipes, &first, &m, &mut saves).map_err(|f| (f.status, f.msg));
        println!("file saved meanwhile: {got:?}");
        assert_eq!(got, Err((409, stale().msg)));
        assert_eq!(on_disk(&data), other);
        let second: Json = body(version(&data, &recipes));
        let mut resaves = |_: &Recolour| -> Hr<()> {
            free.push(m.try_lock().is_ok());
            keep(&recipes, "Moss", &format!("\"{ANUBIS}\": [{DULL}]"), "");
            Ok(())
        };
        let got: Result<Json, (u16, String)> = post(&data, &recipes, &second, &m, &mut resaves).map_err(|f| (f.status, f.msg));
        println!("recolour saved meanwhile: {got:?}");
        assert_eq!(got, Err((409, stale().msg)));
        assert_eq!(on_disk(&data), other);
        assert_eq!(free, vec![true, true]);
    }

    #[test]
    fn bug_with_two_faulty_entries_each_take_out_works_and_use_stays_strict() {
        let (data, recipes): (PB, PB) = dirs("faulty");
        let sand: &str = "    \"Enemy_C_Leever\": {\"name\": \"Sand\"},\r\n";
        let two: String = format!("{{\r\n  \"format\": 1,\r\n  \"enemies\": {{\r\n{sand}    \"Enemy_C_PoeBig\": {{\"name\": \"Ghost\"}}\r\n  }}\r\n}}\r\n");
        fs::write(data.join(FILE), &two).unwrap();
        keep(&recipes, "Moss", &format!("\"{ANUBIS}\": [{BLUE}]"), "");
        let used: Result<Json, (u16, String)> = ask(&data, &recipes, r#"{"op":"use","recipe":"Moss","enemy":"Enemy_C_Anubis","version":"$V"}"#, &mut any);
        println!("{used:?}");
        assert!(matches!(&used, Err((422, m)) if m.contains("the entry changes no skin and no glow")), "{used:?}");
        assert_eq!(on_disk(&data), two);
        let one: Result<Json, (u16, String)> = ask(&data, &recipes, r#"{"op":"take_out","enemy":"Enemy_C_Leever","version":"$V"}"#, &mut any);
        println!("{one:?}");
        assert!(one.is_ok(), "{one:?}");
        assert_eq!(on_disk(&data), two.replace(sand, ""));
        let both: Result<Json, (u16, String)> = ask(&data, &recipes, r#"{"op":"take_out","enemy":"Enemy_C_PoeBig","version":"$V"}"#, &mut any);
        println!("{both:?}\n{}", on_disk(&data));
        assert!(both.is_ok_and(|j| states(&j).is_empty()));
        assert_eq!(sf::parse(&on_disk(&data)).unwrap().len(), 0);
    }

    #[test]
    fn feat_a_written_entry_takes_the_crlf_line_ends_of_the_file_and_a_bom_stays() {
        let (data, recipes): (PB, PB) = dirs("ends");
        keep(&recipes, "Moss", &format!("\"{ANUBIS}\": [{BLUE}]"), "");
        for head in ["", "\u{feff}"] {
            let was: String = format!("{head}{}", start());
            fs::write(data.join(FILE), &was).unwrap();
            let used: Result<Json, (u16, String)> = ask(&data, &recipes, r#"{"op":"use","recipe":"Moss","enemy":"Enemy_C_Anubis","version":"$V"}"#, &mut any);
            let t: String = on_disk(&data);
            println!("{used:?}\n{t:?}");
            assert!(used.is_ok(), "{used:?}");
            assert!(crlf_only(&t) && t.starts_with(&format!("{head}{{")) && t.matches('\n').count() > was.matches('\n').count(), "{t:?}");
            ask(&data, &recipes, r#"{"op":"take_out","enemy":"Enemy_C_Anubis","version":"$V"}"#, &mut any).unwrap();
            assert_eq!(on_disk(&data), was);
        }
    }

    #[test]
    fn feat_a_written_entry_passes_the_builds_file_and_game_checks_for_one_enemy_of_each_group() {
        let Some(mut l) = lib() else { return };
        let (data, recipes): (PB, PB) = dirs("game");
        let mut c: Cache = Cache::default();
        let silver: &str = "Mt_Armor_Enemy_IronKnuckle_Silver_Alb.1";
        keep(&recipes, "Moss", &format!("\"{ANUBIS}\": [{BLUE}]"), r#""Mt_Weight": 4.0"#);
        keep(&recipes, "Steel", &format!("\"{silver}\": [{BLUE}]"), "");
        let mut fit = |r: &Recolour| fits(&mut l, &mut c, r).map_err(|w| Fail::new(422, &w));
        ask(&data, &recipes, r#"{"op":"use","recipe":"Steel","enemy":"Enemy_C_KnuckleSilver","version":"$V"}"#, &mut fit).unwrap();
        ask(&data, &recipes, r#"{"op":"use","recipe":"Moss","enemy":"Enemy_C_Anubis","version":"$V"}"#, &mut fit).unwrap();
        let all: Vec<Recolour> = sf::parse(&on_disk(&data)).unwrap();
        println!("{}", on_disk(&data));
        assert_eq!(all.iter().map(|r| r.class.as_str()).collect::<Vec<_>>(), vec!["Enemy_C_KnuckleSilver", "Enemy_C_Anubis"]);
        for r in &all {
            let v: Verdict = sk::verdict(&mut |p: &str| read_dec(&mut l, p, None), &r.class).unwrap();
            sk::check(r, &v.skins, &v.glow).unwrap();
            assert!(PLAIN.contains(&r.class.as_str()) || LOOK.contains(&r.class.as_str()));
        }
        keep(&recipes, "Dull", &format!("\"{ANUBIS}\": [{BLUE}, {DULL}]"), "");
        keep(&recipes, "Away", "", r#""Mt_Nothing": 1.0"#);
        let before: String = on_disk(&data);
        for (name, says) in [("Dull", "part 1 of Mt_Body_Enemy_Anubis_Alb takes no colour"), ("Away", "its model has no material Mt_Nothing")] {
            let mut fit = |r: &Recolour| fits(&mut l, &mut c, r).map_err(|w| Fail::new(422, &w));
            let body: String = format!(r#"{{"op":"use","recipe":"{name}","enemy":"Enemy_C_Anubis","replace":true,"version":"$V"}}"#);
            let got: Result<Json, (u16, String)> = ask(&data, &recipes, &body, &mut fit);
            println!("{got:?}");
            assert!(matches!(&got, Err((422, m)) if m.contains(says) && m.contains("Enemy_C_Anubis")), "{got:?}");
            assert_eq!(on_disk(&data), before);
        }
    }

    #[test]
    fn feat_the_enemy_list_greys_who_cannot_take_a_recolour_with_the_builds_reason_and_the_second_look_is_quick() {
        let Some(mut l) = lib() else { return };
        let (data, recipes): (PB, PB) = dirs("list");
        let mut c: Cache = Cache::default();
        keep(&recipes, "Moss", &format!("\"{ANUBIS}\": [{BLUE}]"), r#""Mt_Nothing": 1.0"#);
        fs::write(data.join(FILE), start().replace(LEEVER, &format!("{LEEVER},\r\n    \"Enemy_C_Anubis\": {{\"name\": \"Old\", \"glow\": {{\"Mt_Weight\": 1.0}}}}"))).unwrap();
        let listed: Json = list(&data, &recipes).unwrap();
        let recipe: Json = sr::find(&recipes, "Moss").unwrap();
        let t0: Tm = Tm::now();
        let first: Json = enemies(&mut l, &mut c, &recipe, &listed);
        let d1: Du = t0.elapsed();
        assert_eq!(c.verdicts.len(), PLAIN.len() + LOOK.len() + NOT.len());
        let t1: Tm = Tm::now();
        let second: Json = enemies(&mut l, &mut c, &recipe, &listed);
        let d2: Du = t1.elapsed();
        println!("first {d1:?} second {d2:?}\n{first}");
        assert_eq!(first, second);
        assert!(d2 < d1);
        let rows: &[Json] = first.as_arr().unwrap();
        let anubis: &Json = rows.iter().find(|r| r.get("enemy").and_then(Json::as_str) == Some("Enemy_C_Anubis")).unwrap();
        assert_eq!(anubis.get("has").and_then(Json::as_str), Some("Old"));
        assert!(anubis.get("why").and_then(Json::as_str).is_some_and(|w| w.contains("its model has no material Mt_Nothing")), "{anubis}");
        let long: String = "L".repeat(sf::NAME_LEN + 1);
        keep(&recipes, &long, &format!("\"{ANUBIS}\": [{BLUE}]"), "");
        let named: Json = enemies(&mut l, &mut c, &sr::find(&recipes, &long).unwrap(), &listed);
        let row: Option<&Json> = named.as_arr().unwrap().iter().find(|r| r.get("enemy").and_then(Json::as_str) == Some("Enemy_C_Anubis"));
        assert_eq!(row.and_then(|r| r.get("why")).and_then(Json::as_str), Some("custom enemy skins: Enemy_C_Anubis: the name must be at most 40 characters with no control character."), "{named}");
        let beamos: &str = NOT[0].0;
        let mut on_beamos: Json = recipe.clone();
        on_beamos.put("enemy", sk::base(beamos).unwrap().into());
        let b: Json = enemies(&mut l, &mut c, &on_beamos, &listed);
        let found: Option<&Json> = b.as_arr().unwrap().iter().find(|r| r.get("enemy").and_then(Json::as_str) == Some(beamos));
        assert!(found.is_some(), "{b}");
        let row: &Json = found.unwrap();
        assert_eq!(row.get("why").and_then(Json::as_str), Some(format!("{beamos} cannot take a recolour: {}.", NOT[0].1).as_str()));
        assert_eq!(row.get("has"), Some(&Json::Null));
    }
}
