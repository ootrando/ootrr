use std::collections::BTreeSet as BS;
use std::fs;
use std::io::ErrorKind as Ek;
use std::path::{Path as P, PathBuf as PB};

use ootrr_core::json::{self, Json};
use ootrr_web::error::{Fail, Hr};

use crate::recolor::MAX_MAT_LEN;
use crate::skins;

pub const FILE: &str = "data/skin_recipes.json";
const MAX_NAME: usize = 60;
const MAX_RECIPES: usize = 500;
const MAX_SKINS: usize = 64;
const MAX_GLOW: f64 = 40.0;
const KNOWN: [&str; 4] = ["name", "enemy", "skins", "glow"];

struct Doc {
    extra: Vec<(String, Json)>,
    recipes: Vec<Json>,
}

pub fn path(mk: &P) -> PB {
    mk.join(FILE)
}

fn name_of(r: &Json) -> &str {
    r.get("name").and_then(Json::as_str).unwrap_or("")
}

fn broken(why: &str) -> Fail {
    Fail::new(422, &format!("{FILE} {why}, so it was left alone"))
}

fn load(f: &P) -> Hr<Doc> {
    let text: String = match fs::read_to_string(f) {
        Ok(t) => t,
        Err(e) if e.kind() == Ek::NotFound => return Ok(Doc { extra: Vec::new(), recipes: Vec::new() }),
        Err(e) => return Err(Fail::new(500, &format!("{FILE} could not be read ({e}), so it was left alone"))),
    };
    let doc: Json = json::parse(&text).map_err(|e| broken(&format!("is not valid JSON ({e})")))?;
    let Json::Obj(top) = &doc else {
        return Err(broken("is not a JSON object"));
    };
    let mut out: Doc = Doc { extra: Vec::new(), recipes: Vec::new() };
    for (k, v) in top {
        if k != "recipes" {
            out.extra.push((k.clone(), v.clone()));
            continue;
        }
        let arr: &[Json] = v.as_arr().ok_or_else(|| broken("has recipes that are not a list"))?;
        for r in arr {
            if !matches!(r, Json::Obj(_)) || r.get("name").and_then(Json::as_str).is_none() {
                return Err(broken("holds a recipe that is not an object with a name"));
            }
            out.recipes.push(r.clone());
        }
    }
    Ok(out)
}

fn name_ok(n: &str) -> Result<(), String> {
    let len: usize = n.chars().count();
    if len == 0 || len > MAX_NAME || n.chars().any(char::is_control) || n.trim().is_empty() {
        return Err(format!("name must be 1 to {MAX_NAME} characters, not blank, with no control characters"));
    }
    Ok(())
}

fn glow_of(g: &Json) -> Result<Vec<(String, Json)>, String> {
    let all: &[(String, Json)] = g.as_obj().ok_or("glow must be an object of material names and strengths")?;
    for (mat, v) in all {
        if mat.len() > MAX_MAT_LEN || !skins::valid(mat) {
            return Err(format!("a glow material is 1 to {MAX_MAT_LEN} letters, digits and underscores"));
        }
        if !v.as_f64().is_some_and(|n| (0.0..=MAX_GLOW).contains(&n)) {
            return Err(format!("the glow of {mat} must be a number from 0 to {MAX_GLOW}"));
        }
    }
    let mut out: Vec<(String, Json)> = all.to_vec();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

fn clean(j: &Json) -> Result<Json, String> {
    let Json::Obj(m) = j else {
        return Err("recipe must be an object".to_string());
    };
    let name: &str = j.get("name").and_then(Json::as_str).ok_or("recipe needs a name")?;
    name_ok(name)?;
    let enemy: &str = j.get("enemy").and_then(Json::as_str).filter(|s| skins::valid(s)).ok_or("enemy must be a name of letters, digits and underscores")?;
    let glow: Option<Vec<(String, Json)>> = j.get("glow").map(glow_of).transpose()?.filter(|g| !g.is_empty());
    let sk: &[(String, Json)] = match j.get("skins") {
        None => &[],
        Some(s) => s.as_obj().ok_or("skins must be an object of texture names")?,
    };
    if sk.is_empty() && glow.is_none() {
        return Err("a recolour needs a skin with parts or a changed glow".to_string());
    }
    if sk.len() > MAX_SKINS {
        return Err(format!("skins must hold at most {MAX_SKINS} textures"));
    }
    let mut seen: BS<&str> = BS::new();
    let mut parts: usize = 0;
    for (tex, list) in sk {
        if !seen.insert(tex.as_str()) {
            return Err(format!("{tex} is listed twice"));
        }
        let probe: Json = Json::obj().with("skin", tex.as_str().into()).with("parts", list.clone());
        let (_, got): (String, Vec<ootrr_core::tex::parts::Part>) = skins::parse_ready(&probe).map_err(|e| format!("{tex}: {e}"))?;
        parts += got.len();
    }
    if parts == 0 && !sk.is_empty() {
        return Err("a recolour needs at least one part".to_string());
    }
    let mut sorted: Vec<(String, Json)> = sk.to_vec();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out: Json = Json::obj().with("name", name.into()).with("enemy", enemy.into()).with("skins", Json::Obj(sorted));
    if let Some(g) = glow {
        out.put("glow", Json::Obj(g));
    }
    for (k, v) in m {
        if !KNOWN.contains(&k.as_str()) {
            out.put(k, v.clone());
        }
    }
    Ok(out)
}

fn merged(old: &Json, mut new: Json) -> Json {
    if let Json::Obj(m) = old {
        for (k, v) in m {
            if !KNOWN.contains(&k.as_str()) && new.get(k).is_none() {
                new.put(k, v.clone());
            }
        }
    }
    new
}

fn skins_text(sk: &[(String, Json)]) -> String {
    let mut out: String = String::from("{");
    for (i, (tex, list)) in sk.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!("\n        {}: ", Json::Str(tex.clone())));
        match list.as_arr() {
            Some(a) if !a.is_empty() => {
                out.push('[');
                for (n, p) in a.iter().enumerate() {
                    if n > 0 {
                        out.push(',');
                    }
                    out.push_str(&format!("\n          {p}"));
                }
                out.push_str("\n        ]");
            }
            _ => out.push_str(&list.to_string()),
        }
    }
    if !sk.is_empty() {
        out.push_str("\n      ");
    }
    out.push('}');
    out
}

pub(crate) fn recipe_text(r: &Json) -> String {
    let mut out: String = String::from("    {");
    let m: &[(String, Json)] = r.as_obj().unwrap_or(&[]);
    for (i, (k, v)) in m.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let body: String = match (k.as_str(), v.as_obj()) {
            ("skins", Some(sk)) => skins_text(sk),
            _ => v.to_string(),
        };
        out.push_str(&format!("\n      {}: {body}", Json::Str(k.clone())));
    }
    out.push_str("\n    }");
    out
}

fn render(doc: &Doc) -> String {
    let mut out: String = String::from("{\n");
    for (k, v) in &doc.extra {
        out.push_str(&format!("  {}: {v},\n", Json::Str(k.clone())));
    }
    out.push_str("  \"recipes\": [");
    for (i, r) in doc.recipes.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push('\n');
        out.push_str(&recipe_text(r));
    }
    if !doc.recipes.is_empty() {
        out.push_str("\n  ");
    }
    out.push_str("]\n}\n");
    out
}

fn write(f: &P, doc: &mut Doc) -> Hr<()> {
    doc.recipes.sort_by(|a, b| name_of(a).cmp(name_of(b)));
    let text: String = render(doc);
    if let Some(dir) = f.parent() {
        fs::create_dir_all(dir).map_err(|e| Fail::new(500, &format!("{} could not be made: {e}", dir.display())))?;
    }
    let mut tmp: std::ffi::OsString = f.as_os_str().to_os_string();
    tmp.push(".tmp");
    let tmp: PB = PB::from(tmp);
    fs::write(&tmp, text.as_bytes()).map_err(|e| Fail::new(500, &format!("{FILE} could not be written: {e}")))?;
    if let Err(e) = fs::rename(&tmp, f) {
        let _ = fs::remove_file(&tmp);
        return Err(Fail::new(500, &format!("{FILE} could not be put in place: {e}")));
    }
    Ok(())
}

fn listing(doc: &Doc) -> Json {
    let mut rs: Vec<Json> = doc.recipes.clone();
    rs.sort_by(|a, b| name_of(a).cmp(name_of(b)));
    Json::obj().with("recipes", Json::Arr(rs))
}

pub fn list(f: &P) -> Hr<Json> {
    Ok(listing(&load(f)?))
}

fn save(f: &P, recipe: &Json, replace: bool) -> Hr<Json> {
    let new: Json = clean(recipe).map_err(|e| Fail::bad(&e))?;
    let mut doc: Doc = load(f)?;
    let name: String = name_of(&new).to_string();
    match doc.recipes.iter().position(|r| name_of(r) == name) {
        Some(i) => {
            if !replace {
                return Err(Fail::new(409, &format!("A recolour named {name:?} is already saved.")));
            }
            let old: Json = doc.recipes[i].clone();
            doc.recipes[i] = merged(&old, new);
        }
        None => {
            if doc.recipes.len() >= MAX_RECIPES {
                return Err(Fail::new(409, &format!("{MAX_RECIPES} recolours are saved already. Remove one first.")));
            }
            doc.recipes.push(new);
        }
    }
    write(f, &mut doc)?;
    Ok(listing(&doc))
}

fn remove(f: &P, name: &str) -> Hr<Json> {
    let mut doc: Doc = load(f)?;
    let before: usize = doc.recipes.len();
    doc.recipes.retain(|r| name_of(r) != name);
    if doc.recipes.len() == before {
        return Err(Fail::new(404, &format!("No recolour named {name:?} is saved.")));
    }
    write(f, &mut doc)?;
    Ok(listing(&doc))
}

pub(crate) fn replace_of(j: &Json) -> Hr<bool> {
    match j.get("replace") {
        None | Some(Json::Null) => Ok(false),
        Some(Json::Bool(b)) => Ok(*b),
        Some(_) => Err(Fail::bad("replace must be true or false")),
    }
}

pub(crate) fn find(f: &P, name: &str) -> Hr<Json> {
    load(f)?.recipes.into_iter().find(|r| name_of(r) == name).ok_or_else(|| Fail::new(404, &format!("No recolour named {name:?} is saved.")))
}

pub fn post(f: &P, j: &Json) -> Hr<Json> {
    match j.get("op").and_then(Json::as_str) {
        Some("save") => {
            let recipe: &Json = j.get("recipe").ok_or_else(|| Fail::bad("save needs a recipe"))?;
            save(f, recipe, replace_of(j)?)
        }
        Some("remove") => {
            let name: &str = j.get("name").and_then(Json::as_str).ok_or_else(|| Fail::bad("remove needs a name"))?;
            remove(f, name)
        }
        _ => Err(Fail::bad("op must be save or remove")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use json::parse as jp;

    fn root(n: &str) -> PB {
        let d: PB = std::env::temp_dir().join(format!("ootrr-skin-recipes-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn part(to: &str) -> String {
        format!("{{\"to\":\"{to}\",\"pick\":\"hue\",\"light\":[0.0,1.0],\"mid\":25.5,\"span\":15.0}}")
    }

    fn recipe(name: &str, to: &str) -> Json {
        jp(&format!("{{\"name\":{},\"enemy\":\"Enemy_X\",\"skins\":{{\"B_Alb\":[{}],\"A_Alb\":[{},{}]}}}}", Json::Str(name.to_string()), part(to), part(to), part("#000000"))).unwrap()
    }

    fn names(j: &Json) -> Vec<String> {
        j.get("recipes").and_then(Json::as_arr).unwrap().iter().map(|r| name_of(r).to_string()).collect()
    }

    #[test]
    fn save_lists_sorted_by_name_and_writes_one_part_a_line() {
        let r: PB = root("sorted");
        let f: PB = path(&r);
        save(&f, &recipe("Zed", "#112233"), false).unwrap();
        save(&f, &recipe("Alpha", "#445566"), false).unwrap();
        let got: Json = list(&f).unwrap();
        assert_eq!(names(&got), ["Alpha", "Zed"]);
        let text: String = fs::read_to_string(&f).unwrap();
        assert_eq!(text.lines().filter(|l| l.trim_start().starts_with("{\"to\"")).count(), 6);
        assert!(text.lines().all(|l| l.matches("\"to\"").count() <= 1));
        assert_eq!(jp(&text).unwrap().get("recipes").and_then(Json::as_arr).unwrap().len(), 2);
        let first: &Json = &got.get("recipes").and_then(Json::as_arr).unwrap()[0];
        let keys: Vec<&str> = first.get("skins").and_then(Json::as_obj).unwrap().iter().map(|e| e.0.as_str()).collect();
        assert_eq!(keys, ["A_Alb", "B_Alb"]);
        let mut left: Vec<String> = fs::read_dir(r.join("data")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        left.sort();
        assert_eq!(left, ["skin_recipes.json"]);
    }

    #[test]
    fn a_name_that_exists_is_refused_unless_replace_is_true() {
        let r: PB = root("twin");
        let f: PB = path(&r);
        save(&f, &recipe("One", "#112233"), false).unwrap();
        let before: String = fs::read_to_string(&f).unwrap();
        let e: Fail = save(&f, &recipe("One", "#aabbcc"), false).unwrap_err();
        assert_eq!(e.status, 409);
        assert_eq!(fs::read_to_string(&f).unwrap(), before);
        let got: Json = save(&f, &recipe("One", "#aabbcc"), true).unwrap();
        assert_eq!(names(&got), ["One"]);
        let text: String = fs::read_to_string(&f).unwrap();
        assert!(text.contains("#aabbcc") && !text.contains("#112233"));
    }

    #[test]
    fn remove_takes_one_name_out_and_a_missing_name_is_not_found() {
        let r: PB = root("remove");
        let f: PB = path(&r);
        save(&f, &recipe("A", "#112233"), false).unwrap();
        save(&f, &recipe("B", "#112233"), false).unwrap();
        assert_eq!(remove(&f, "Nope").unwrap_err().status, 404);
        assert_eq!(names(&remove(&f, "A").unwrap()), ["B"]);
        assert_eq!(names(&list(&f).unwrap()), ["B"]);
        assert_eq!(names(&remove(&f, "B").unwrap()), Vec::<String>::new());
        assert!(jp(&fs::read_to_string(&f).unwrap()).is_ok());
    }

    #[test]
    fn a_file_that_cannot_be_read_is_never_overwritten() {
        let r: PB = root("broken");
        let f: PB = path(&r);
        fs::create_dir_all(&r.join("data")).unwrap();
        for bad in ["not json at all", "[1,2]", "{\"recipes\":5}", "{\"recipes\":[7]}", "{\"recipes\":[{\"enemy\":\"E\"}]}", ""] {
            fs::write(&f, bad).unwrap();
            assert_eq!(save(&f, &recipe("One", "#112233"), true).unwrap_err().status, 422, "{bad}");
            assert_eq!(remove(&f, "One").unwrap_err().status, 422, "{bad}");
            assert_eq!(list(&f).unwrap_err().status, 422, "{bad}");
            assert_eq!(fs::read_to_string(&f).unwrap(), bad);
        }
        fs::remove_file(&f).unwrap();
        fs::create_dir_all(&f).unwrap();
        assert_eq!(save(&f, &recipe("One", "#112233"), true).unwrap_err().status, 500);
        assert!(f.is_dir());
        assert!(!r.join("data").join("skin_recipes.json.tmp").exists());
    }

    #[test]
    fn parts_are_checked_by_the_paint_code_and_a_bad_one_writes_nothing() {
        let r: PB = root("parts");
        let f: PB = path(&r);
        let bad: [&str; 9] = [
            r##"{"name":"a","enemy":"E","skins":{"A_Alb":[{"to":"red","pick":"hue"}]}}"##,
            r##"{"name":"a","enemy":"E","skins":{"A_Alb":[{"to":"#112233","pick":"blue"}]}}"##,
            r##"{"name":"a","enemy":"E","skins":{"A_Alb":[{"to":"#112233","pick":"hue","light":[0.9,0.1]}]}}"##,
            r##"{"name":"a","enemy":"E","skins":{"A_Alb":[{"to":"#112233","pick":"hue","span":0}]}}"##,
            r##"{"name":"a","enemy":"E","skins":{"A/../B":[{"to":"#112233","pick":"hue"}]}}"##,
            r##"{"name":"a","enemy":"E","skins":{"A_Alb":[]}}"##,
            r##"{"name":"a","enemy":"E","skins":{}}"##,
            r##"{"name":"a","enemy":"E F","skins":{"A_Alb":[{"to":"#112233","pick":"hue"}]}}"##,
            r##"{"name":"a","enemy":"E","skins":{"A_Alb":[{"to":"#112233","pick":"hue"},{"to":"#112233","pick":"hue"},{"to":"#112233","pick":"hue"},{"to":"#112233","pick":"hue"},{"to":"#112233","pick":"hue"},{"to":"#112233","pick":"hue"},{"to":"#112233","pick":"hue"},{"to":"#112233","pick":"hue"},{"to":"#112233","pick":"hue"}]}}"##,
        ];
        for b in bad {
            assert_eq!(save(&f, &jp(b).unwrap(), false).unwrap_err().status, 400, "{b}");
        }
        assert!(!f.exists());
        assert_eq!(save(&f, &jp(r##"{"name":"a","enemy":"E","skins":{"A_Alb":[{"to":"#112233","pick":"grey"}]}}"##).unwrap(), false).map(|j| names(&j)).unwrap(), ["a"]);
    }

    #[test]
    fn feat_a_recolour_of_numbered_skins_saves_and_an_old_recolour_loads_unchanged() {
        let r: PB = root("numbered");
        let f: PB = path(&r);
        save(&f, &recipe("Old", "#112233"), false).unwrap();
        let old: Json = list(&f).unwrap().get("recipes").and_then(Json::as_arr).unwrap()[0].clone();
        let p: String = part("#445566");
        let new: Json = jp(&format!("{{\"name\":\"New\",\"enemy\":\"Enemy_IronKnuckle_Silver\",\"skins\":{{\"Mt_Armor_X_Alb.1\":[{p}],\"Mt_Armor_X_Alb.0\":[{p}],\"Mt_Body_X_Alb\":[{p}]}}}}")).unwrap();
        let got: Json = save(&f, &new, false).unwrap();
        let rs: &[Json] = got.get("recipes").and_then(Json::as_arr).unwrap();
        assert_eq!(names(&got), ["New", "Old"]);
        let keys: Vec<&str> = rs[0].get("skins").and_then(Json::as_obj).unwrap().iter().map(|e| e.0.as_str()).collect();
        assert_eq!(keys, ["Mt_Armor_X_Alb.0", "Mt_Armor_X_Alb.1", "Mt_Body_X_Alb"]);
        assert_eq!(rs[1], old);
        for bad in ["A_Alb.123", "A_Alb.0.png", "A_Alb."] {
            let b: Json = jp(&format!("{{\"name\":\"b\",\"enemy\":\"E\",\"skins\":{{\"{bad}\":[{p}]}}}}")).unwrap();
            assert_eq!(save(&f, &b, false).unwrap_err().status, 400, "{bad}");
        }
        assert_eq!(names(&list(&f).unwrap()), ["New", "Old"]);
    }

    #[test]
    fn feat_a_recolour_with_a_part_that_has_no_colour_is_refused_naming_the_part() {
        let r: PB = root("colourless");
        let f: PB = path(&r);
        let e: Fail = save(&f, &jp(r##"{"name":"a","enemy":"E","skins":{"A_Alb":[{"to":"#112233","pick":"hue"},{"pick":"hue"}]}}"##).unwrap(), false).unwrap_err();
        assert_eq!((e.status, e.msg.as_str()), (400, "A_Alb: part 1 has no new colour yet"));
        assert!(!f.exists());
    }

    #[test]
    fn feat_an_area_is_saved_and_loaded_a_bad_one_names_its_part_and_an_old_recolour_keeps_its_bytes() {
        let r: PB = root("area");
        let f: PB = path(&r);
        save(&f, &recipe("Old", "#112233"), false).unwrap();
        let before: String = fs::read_to_string(&f).unwrap();
        let old: String = recipe_text(&list(&f).unwrap().get("recipes").and_then(Json::as_arr).unwrap()[0]);
        assert!(before.contains(&old));
        let bad: Json = jp(r##"{"name":"Bad","enemy":"E","skins":{"A_Alb":[{"to":"#112233","pick":"hue","area":[0.5,0.2,0.1,0.6]}]}}"##).unwrap();
        let e: Fail = save(&f, &bad, false).unwrap_err();
        assert_eq!(e.status, 400);
        assert!(e.msg.starts_with("A_Alb: part 0: area must be"), "{}", e.msg);
        assert_eq!(fs::read_to_string(&f).unwrap(), before);
        let p: &str = r##"{"to":"#445566","pick":"hue","light":[0.0,1.0],"mid":25.5,"span":15.0,"area":[0.1,0.2,0.5,0.6]}"##;
        save(&f, &jp(&format!(r##"{{"name":"Boxed","enemy":"E","skins":{{"A_Alb":[{p}]}}}}"##)).unwrap(), false).unwrap();
        let text: String = fs::read_to_string(&f).unwrap();
        assert!(text.contains(&old) && text.contains(p), "{text}");
        let got: Json = list(&f).unwrap();
        let boxed: &Json = got.get("recipes").and_then(Json::as_arr).unwrap().iter().find(|r| name_of(r) == "Boxed").unwrap();
        let part: &Json = &boxed.get("skins").and_then(|s| s.get("A_Alb")).and_then(Json::as_arr).unwrap()[0];
        assert_eq!(part, &jp(p).unwrap());
        assert_eq!(part.get("area").and_then(Json::as_arr).map(|a| a.len()), Some(4));
    }

    #[test]
    fn feat_a_recolour_holds_glow_alone_or_with_skins_and_one_without_glow_keeps_its_bytes() {
        let r: PB = root("glow");
        let f: PB = path(&r);
        save(&f, &recipe("Old", "#112233"), false).unwrap();
        let (a, b): (String, String) = (part("#112233"), part("#000000"));
        let want: String = format!("{{\n  \"recipes\": [\n    {{\n      \"name\": \"Old\",\n      \"enemy\": \"Enemy_X\",\n      \"skins\": {{\n        \"A_Alb\": [\n          {a},\n          {b}\n        ],\n        \"B_Alb\": [\n          {a}\n        ]\n      }}\n    }}\n  ]\n}}\n");
        assert_eq!(fs::read_to_string(&f).unwrap(), want);
        let mut empty: Json = recipe("Old", "#112233");
        empty.put("glow", Json::obj());
        save(&f, &empty, true).unwrap();
        assert_eq!(fs::read_to_string(&f).unwrap(), want);
        save(&f, &jp(r#"{"name":"Lit","enemy":"Enemy_Anubis","glow":{"Mt_Mouth":0,"Mt_Eye":12.5}}"#).unwrap(), false).unwrap();
        let mut both: Json = recipe("Both", "#445566");
        both.put("glow", jp(r#"{"Mt_Eye":40}"#).unwrap());
        let got: Json = save(&f, &both, false).unwrap();
        let text: String = fs::read_to_string(&f).unwrap();
        assert!(text.contains(&recipe_text(&list(&f).unwrap().get("recipes").and_then(Json::as_arr).unwrap()[2])));
        let by = |n: &str| got.get("recipes").and_then(Json::as_arr).unwrap().iter().find(|x| name_of(x) == n).unwrap().clone();
        let lit: Json = by("Lit");
        assert_eq!(lit.get("glow"), Some(&jp(r#"{"Mt_Eye":12.5,"Mt_Mouth":0}"#).unwrap()));
        assert_eq!(lit.get("skins"), Some(&Json::obj()));
        assert_eq!(by("Both").get("glow"), Some(&jp(r#"{"Mt_Eye":40}"#).unwrap()));
        assert_eq!(by("Old").get("glow"), None);
        save(&f, &recipe("Both", "#445566"), true).unwrap();
        let after: Json = list(&f).unwrap();
        assert_eq!(after.get("recipes").and_then(Json::as_arr).unwrap().iter().find(|x| name_of(x) == "Both").unwrap().get("glow"), None);
        assert!(text.contains("\"glow\": {\"Mt_Eye\":12.5,\"Mt_Mouth\":0}"), "{text}");
    }

    #[test]
    fn feat_a_bad_glow_is_refused_in_one_sentence_and_writes_nothing() {
        let r: PB = root("badglow");
        let f: PB = path(&r);
        let long: String = "M".repeat(MAX_MAT_LEN + 1);
        let cases: Vec<(String, &str)> = vec![
            ("5".to_string(), "glow must be an object of material names and strengths"),
            ("[1]".to_string(), "glow must be an object of material names and strengths"),
            (r#"{"Mt_Eye":"5"}"#.to_string(), "the glow of Mt_Eye must be a number from 0 to 40"),
            (r#"{"Mt_Eye":40.01}"#.to_string(), "the glow of Mt_Eye must be a number from 0 to 40"),
            (r#"{"Mt_Eye":-1}"#.to_string(), "the glow of Mt_Eye must be a number from 0 to 40"),
            (r#"{"Mt_Eye":null}"#.to_string(), "the glow of Mt_Eye must be a number from 0 to 40"),
            (format!(r#"{{"{long}":1}}"#), "a glow material is 1 to 64 letters, digits and underscores"),
            (r#"{"Mt Eye":1}"#.to_string(), "a glow material is 1 to 64 letters, digits and underscores"),
            (r#"{"":1}"#.to_string(), "a glow material is 1 to 64 letters, digits and underscores"),
            ("{}".to_string(), "a recolour needs a skin with parts or a changed glow"),
        ];
        for (g, why) in &cases {
            let e: Fail = save(&f, &jp(&format!(r#"{{"name":"a","enemy":"E","glow":{g}}}"#)).unwrap(), false).unwrap_err();
            assert_eq!((e.status, e.msg.as_str()), (400, *why), "{g}");
        }
        let e: Fail = save(&f, &jp(r#"{"name":"a","enemy":"E","skins":{}}"#).unwrap(), false).unwrap_err();
        assert_eq!(e.msg, "a recolour needs a skin with parts or a changed glow");
        assert!(save(&f, &jp(r#"{"name":"a","enemy":"E"}"#).unwrap(), false).is_err());
        assert!(!f.exists());
        let ok: String = format!(r#"{{"name":"a","enemy":"E","glow":{{"{}":0}}}}"#, "M".repeat(MAX_MAT_LEN));
        assert!(save(&f, &jp(&ok).unwrap(), false).is_ok());
    }

    #[test]
    fn names_are_one_to_sixty_characters_without_control_characters() {
        let r: PB = root("names");
        let f: PB = path(&r);
        let long: String = "n".repeat(61);
        for bad in ["", "   ", "a\tb", "a\nb", "a\u{7f}b", long.as_str()] {
            assert_eq!(save(&f, &recipe(bad, "#112233"), false).unwrap_err().status, 400, "{bad:?}");
        }
        let ok60: String = "é".repeat(60);
        for good in ["x", "Dark Like Like (red)", ok60.as_str()] {
            assert!(save(&f, &recipe(good, "#112233"), false).is_ok(), "{good:?}");
        }
        assert_eq!(names(&list(&f).unwrap()).len(), 3);
        assert!(post(&f, &jp(r#"{"op":"save"}"#).unwrap()).is_err());
        assert!(post(&f, &jp(r#"{"op":"x"}"#).unwrap()).is_err());
        assert!(post(&f, &jp(r#"{"op":"remove"}"#).unwrap()).is_err());
    }

    #[test]
    fn unknown_keys_are_kept_through_a_save_and_a_replace() {
        let r: PB = root("unknown");
        let f: PB = path(&r);
        fs::create_dir_all(&r.join("data")).unwrap();
        let seed: &str = r##"{"version":3,"recipes":[{"name":"Old","enemy":"Enemy_Y","note":"keep me","skins":{"Y_Alb":[{"to":"#010203","pick":"grey","tag":"x"}]}}],"other":{"a":1}}"##;
        fs::write(&f, seed).unwrap();
        save(&f, &recipe("New", "#112233"), false).unwrap();
        let mut again: Json = recipe("Old", "#112233");
        again.put("extra", "mine".into());
        save(&f, &again, true).unwrap();
        let doc: Json = jp(&fs::read_to_string(&f).unwrap()).unwrap();
        assert_eq!(doc.get("version").and_then(Json::as_i64), Some(3));
        assert!(doc.get("other").is_some());
        let old: &Json = doc.get("recipes").and_then(Json::as_arr).unwrap().iter().find(|x| name_of(x) == "Old").unwrap();
        assert_eq!(old.get("note").and_then(Json::as_str), Some("keep me"));
        assert_eq!(old.get("extra").and_then(Json::as_str), Some("mine"));
        let other_seed: String = seed.replace("Old", "Keep");
        fs::write(&f, &other_seed).unwrap();
        save(&f, &recipe("Zed", "#112233"), false).unwrap();
        let kept: String = fs::read_to_string(&f).unwrap();
        assert!(kept.contains("\"tag\":\"x\"") && kept.contains("\"note\": \"keep me\""));
    }

    #[test]
    fn post_routes_save_and_remove_and_reads_replace_as_a_bool() {
        let r: PB = root("post");
        let f: PB = path(&r);
        let body = |replace: &str| jp(&format!("{{\"op\":\"save\",\"replace\":{replace},\"recipe\":{}}}", recipe("P", "#112233"))).unwrap();
        assert_eq!(names(&post(&f, &body("false")).unwrap()), ["P"]);
        assert_eq!(post(&f, &body("false")).unwrap_err().status, 409);
        assert_eq!(post(&f, &body("true")).map(|j| names(&j)).unwrap(), ["P"]);
        assert_eq!(post(&f, &body("\"yes\"")).unwrap_err().status, 400);
        assert_eq!(names(&post(&f, &jp(r#"{"op":"remove","name":"P"}"#).unwrap()).unwrap()).len(), 0);
    }
}
