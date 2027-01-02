use std::collections::BTreeMap as BM;
use std::fs;
use std::io::ErrorKind as IK;
use std::path::{Path as P, PathBuf as PB};
use std::sync::MutexGuard as MG;

use ootrr_core::custom_enemies::pack as pk;
use ootrr_core::enemy_rando::data as ed;
use ootrr_core::error::Res;
use ootrr_core::fight::cards::{Cards as Cs, Names as Nm};
use ootrr_core::fight::recipe::{self as rc, Recipe as Rp};
use ootrr_core::fight::view::{self as fv, Inputs as In};
use ootrr_core::json::{self as jn, Json};
use ootrr_core::romfs::Romfs as Rf;
use ootrr_core::sarc::{self as sr, Entry as En};
use ootrr_web::error::{Fail, Hr};

pub const ENEMY: &str = "Enemy_C_MoblinClub";
#[cfg(test)]
pub const BASE: &str = "Enemy_Moblin_Club";

pub type Out = (u16, Json);

pub struct Entry {
    pub enemy: String,
    pub base: String,
    pub name: String,
    pub family: String,
    pub kind_type: String,
    pub has_recipe: bool,
    pub non_combat: bool,
}

fn kind_type_str(t: ed::KindType) -> &'static str {
    match t {
        ed::KindType::Ordinary => "ordinary",
        ed::KindType::Miniboss => "miniboss",
        ed::KindType::Boss => "boss",
        ed::KindType::Mimic => "mimic",
        ed::KindType::Other => "other",
    }
}

fn is_non_combat_actor(id: &str, reason: Option<&str>) -> bool {
    id.contains("_Dictionary")
        || id.ends_with("_Haribote")
        || id.ends_with("_Dummy")
        || id.ends_with("_EffectLocater")
        || id.ends_with("_ClimaxOnly")
        || id.ends_with("_Leaf")
        || reason.is_some_and(|r| r.contains("not an enemy") || r.contains("out of scope"))
}

pub struct BaseEntry {
    pub id: String,
    pub name: String,
}

fn human_base(id: &str) -> String {
    let stripped: &str = id.strip_prefix("Enemy_").unwrap_or(id);
    let mut out: String = String::with_capacity(stripped.len() + 4);
    let mut prev_lower: bool = false;
    for ch in stripped.chars() {
        if ch == '_' {
            if !out.ends_with(' ') && !out.is_empty() {
                out.push(' ');
            }
            prev_lower = false;
        } else {
            if prev_lower && ch.is_ascii_uppercase() {
                out.push(' ');
            }
            out.push(ch);
            prev_lower = ch.is_ascii_lowercase();
        }
    }
    out
}

pub fn bases(game: Option<&P>) -> Vec<BaseEntry> {
    let Some(g) = game else {
        return Vec::new();
    };
    let Ok(rf) = Rf::open(g) else {
        return Vec::new();
    };
    let Ok(files) = rf.list("Pack/Actor") else {
        return Vec::new();
    };
    let kd: Option<&ed::Data> = ed::data().ok();
    let mut out: Vec<BaseEntry> = Vec::new();
    for path in files {
        let file: &str = path.rsplit('/').next().unwrap_or(path.as_str());
        let Some(id) = file.strip_suffix(".pack.zs") else {
            continue;
        };
        if !id.starts_with("Enemy_") || id.starts_with("Enemy_C_") {
            continue;
        }
        let reason: Option<&str> = kd.and_then(|d| d.kinds.get(id)).and_then(|k| k.soul_exempt_reason.as_deref());
        if is_non_combat_actor(id, reason) {
            continue;
        }
        let name: String = kd
            .and_then(|d| d.kinds.get(id))
            .map(|k| k.name.clone())
            .unwrap_or_else(|| human_base(id));
        out.push(BaseEntry { id: id.to_string(), name });
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

fn dir_of(data: &P) -> PB {
    data.join("behaviors")
}

pub(crate) fn file_of(data: &P, enemy: &str) -> PB {
    dir_of(data).join(format!("{enemy}.json"))
}

pub fn all(data: Option<&P>) -> Vec<Entry> {
    let mut map: BM<String, Entry> = BM::new();
    let kd: Option<&ed::Data> = ed::data().ok();
    if let Some(d) = kd {
        for k in d.kinds.values() {
            let base: &str = match k.source {
                ed::Source::Custom => match k.base.as_deref().filter(|b| !b.is_empty()) {
                    Some(b) => b,
                    None => continue,
                },
                ed::Source::Vanilla if valid_base_id(&k.id) => k.id.as_str(),
                _ => continue,
            };
            let has_recipe: bool = data.is_some_and(|dir| file_of(dir, &k.id).is_file());
            let family: String = if k.family.is_empty() { k.name.clone() } else { human_base(&k.family) };
            let kind_type: String = kind_type_str(k.kind_type).to_string();
            let non_combat: bool = !k.id.starts_with("Enemy_C_") && is_non_combat_actor(&k.id, k.soul_exempt_reason.as_deref());
            map.insert(
                k.id.clone(),
                Entry { enemy: k.id.clone(), base: base.to_string(), name: k.name.clone(), family, kind_type, has_recipe, non_combat },
            );
        }
    }
    if let Some(dir) = data
        && let Ok(rd) = fs::read_dir(dir_of(dir))
    {
        for e in rd.flatten() {
            let p: PB = e.path();
            if p.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            let Ok(text) = fs::read_to_string(&p) else {
                continue;
            };
            let Ok(r) = rc::parse(&text) else {
                continue;
            };
            if let Some(cur) = map.get_mut(&r.enemy) {
                cur.has_recipe = true;
            } else {
                let base_k: Option<&ed::Kind> = kd.and_then(|d| d.kinds.get(&r.base));
                let name: String = base_k.map(|k| k.name.clone()).unwrap_or_else(|| r.enemy.trim_start_matches("Enemy_C_").to_string());
                let family: String = base_k.map(|k| if k.family.is_empty() { k.name.clone() } else { human_base(&k.family) }).unwrap_or_else(|| name.clone());
                let kind_type: String = base_k.map(|k| kind_type_str(k.kind_type)).unwrap_or("ordinary").to_string();
                let non_combat: bool = !r.enemy.starts_with("Enemy_C_") && is_non_combat_actor(&r.enemy, None);
                map.insert(r.enemy.clone(), Entry { enemy: r.enemy, base: r.base, name, family, kind_type, has_recipe: true, non_combat });
            }
        }
    }
    let mut out: Vec<Entry> = map.into_values().collect();
    out.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.enemy.cmp(&b.enemy)));
    out
}

pub fn base_of(data: Option<&P>, enemy: &str) -> Option<String> {
    all(data).into_iter().find(|e| e.enemy == enemy).map(|e| e.base)
}

pub fn name_of(enemy: &str) -> String {
    all(None)
        .into_iter()
        .find(|e| e.enemy == enemy)
        .map_or_else(|| if valid_base_id(enemy) { human_base(enemy) } else { "enemy".to_string() }, |e| e.name)
}

pub fn list(game: Option<&P>, data: Option<&P>) -> Json {
    let rows: Vec<Json> = all(data)
        .into_iter()
        .map(|e| {
            let in_place: bool = e.enemy == e.base;
            Json::obj()
                .with("enemy", Json::Str(e.enemy))
                .with("base", Json::Str(e.base))
                .with("name", Json::Str(e.name))
                .with("family", Json::Str(e.family))
                .with("kind_type", Json::Str(e.kind_type))
                .with("has_recipe", Json::Bool(e.has_recipe))
                .with("in_place", Json::Bool(in_place))
                .with("non_combat", Json::Bool(e.non_combat))
        })
        .collect();
    let base_rows: Vec<Json> = bases(game)
        .into_iter()
        .map(|b| Json::obj().with("id", Json::Str(b.id)).with("name", Json::Str(b.name)))
        .collect();
    Json::obj().with("enemies", Json::Arr(rows)).with("bases", Json::Arr(base_rows))
}

fn valid_custom_id(enemy: &str) -> bool {
    let Some(rest) = enemy.strip_prefix("Enemy_C_") else {
        return false;
    };
    (9..=64).contains(&enemy.len()) && !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn valid_base_id(base: &str) -> bool {
    let Some(rest) = base.strip_prefix("Enemy_") else {
        return false;
    };
    !base.starts_with("Enemy_C_") && !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

pub fn create(game: Option<&P>, data: Option<&P>, enemy: &str, base: &str) -> Hr<Out> {
    if !valid_custom_id(enemy) {
        return Err(Fail::bad("custom enemy id must start with Enemy_C_, be 9-64 characters, and use only letters, digits, or underscores"));
    }
    if !valid_base_id(base) {
        return Err(Fail::bad("base must be a vanilla Enemy_* actor id"));
    }
    let d: &P = need(data)?;
    let g: &P = game.ok_or_else(|| Fail::new(409, "the behavior page reads the game from one folder or package: open it without an update"))?;
    let rf: Rf = Rf::open(g)?;
    if !rf.has(&pk::pack_of(base))? {
        return Err(Fail::bad(&format!("vanilla base enemy {base} was not found in the game")));
    }
    let p: PB = file_of(d, enemy);
    {
        let _g: MG<'static, ()> = crate::data_lock::hold();
        if p.exists() || base_of(Some(d), enemy).is_some() {
            return Err(Fail::new(409, &format!("{enemy} already exists")));
        }
        let r: Rp = Rp { format: rc::FORMAT_V2, enemy: enemy.to_string(), base: base.to_string(), changes: Vec::new(), enhanced: Vec::new(), multiplayer: Vec::new(), inherit_base_layers: true, layout: None };
        let fail = |e: String| Fail::new(500, &format!("{} was not created: {e}", p.display()));
        fs::create_dir_all(dir_of(d)).map_err(|e| fail(e.to_string()))?;
        crate::logic_win::write_atomic(&p, &rc::write(&r)).map_err(|e| fail(e.to_string()))?;
    }
    let (st, a): Out = view(Some(g), Some(d), enemy)?;
    Ok((st, a.with("ok", Json::Bool(true)).with("enemy", Json::Str(enemy.to_string())).with("base", Json::Str(base.to_string()))))
}

fn other(enemy: &str) -> Fail {
    Fail::bad(&format!("{enemy} is not a known enemy"))
}

fn ours_with(game: Option<&P>, data: Option<&P>, enemy: &str) -> Hr<String> {
    if let Some(base) = base_of(data, enemy) {
        return Ok(base);
    }
    if valid_base_id(enemy)
        && let Some(g) = game
        && Rf::open(g).ok().and_then(|r| r.has(&pk::pack_of(enemy)).ok()).unwrap_or(false)
    {
        return Ok(enemy.to_string());
    }
    Err(other(enemy))
}

fn base_recipe(data: Option<&P>, base: &str) -> Option<Rp> {
    if let Some(dir) = data
        && let Ok(text) = fs::read_to_string(file_of(dir, base))
        && let Ok(rec) = rc::parse(&text)
    {
        return Some(rec);
    }
    ootrr_core::custom_enemies::shipped_in_place()
        .ok()
        .and_then(|list| list.into_iter().find(|x| x.enemy == base))
}

pub(crate) fn resolve_enhanced(data: Option<&P>, r: &Rp, paused: &[&str]) -> Result<Rp, rc::Refusal> {
    let base: Option<Rp> = if r.enemy == r.base { None } else { base_recipe(data, &r.base) };
    r.resolve_layers(base.as_ref(), true, false, paused)
}

#[cfg(test)]
pub(crate) fn file(data: &P) -> PB {
    file_of(data, ENEMY)
}

fn empty_recipe(enemy: &str, base: &str) -> Json {
    Json::obj()
        .with("format", Json::Int(i64::from(rc::FORMAT_V2)))
        .with("enemy", Json::Str(enemy.to_string()))
        .with("base", Json::Str(base.to_string()))
        .with("changes", Json::Arr(Vec::new()))
}

fn look(game: &P, r: &Rp) -> Res<Json> {
    let mut rf: Rf = Rf::open(game)?;
    let pack: Vec<En> = sr::parse(&rf.read_zs(&pk::pack_of(&r.base))?)?;
    let asb_path: String = format!("AS/{}.root.asb.zs", r.base);
    let asb: Option<Vec<u8>> = if rf.has(&asb_path)? { Some(rf.read_zs(&asb_path)?) } else { None };
    let (cs, nm): (Cs, Nm) = (Cs::load()?, Nm::load()?);
    Ok(fv::view(&In { pack: &pack, recipe: r, cards: &cs, names: &nm, asb: asb.as_deref() }, &mut rf))
}

fn checked(game: Option<&P>, data: Option<&P>, rec: &Json, preview: Option<&[Json]>, saving: bool) -> Hr<Result<(Rp, Json), Json>> {
    let enemy: &str = rec.get("enemy").and_then(Json::as_str).unwrap_or("");
    let want_base: String = ours_with(game, data, enemy)?;
    if rec.get("base").and_then(Json::as_str) != Some(want_base.as_str()) {
        return Err(other(enemy));
    }
    let r: Rp = match rc::parse(&rec.to_string()) {
        Ok(r) => r,
        Err(f) => return Ok(Err(Json::obj().with("refusal", f.json()))),
    };
    let g: &P = game.ok_or_else(|| Fail::new(409, "the behavior page reads the game from one folder or package: open it without an update"))?;
    let mut v: Json = look(g, &r)?;
    let mut selected: Json = rec.clone();
    if saving || preview.is_some() {
        if let Some(f) = v.get("refusal").filter(|f| **f != Json::Null) {
            return Ok(Err(Json::obj().with("refusal", f.clone())));
        }
        let paused: Vec<&str> = preview.unwrap_or_default().iter().map(|id| id.as_str().ok_or_else(|| Fail::bad("give card ids to pause"))).collect::<Hr<_>>()?;
        if saving && (preview.is_none() || !paused.is_empty()) {
            let full: Rp = match resolve_enhanced(data, &r, &[]) {
                Ok(x) => x,
                Err(e) => return Ok(Err(Json::obj().with("refusal", e.json()))),
            };
            if let Some(f) = look(g, &full)?.get("refusal").filter(|f| **f != Json::Null) {
                return Ok(Err(Json::obj().with("refusal", f.clone())));
            }
        }
        if preview.is_some() {
            let effective: Rp = match resolve_enhanced(data, &r, &paused) {
                Ok(x) => x,
                Err(e) => return Ok(Err(Json::obj().with("refusal", e.json()))),
            };
            v = look(g, &effective)?;
            selected = jn::parse(&rc::write(&effective))?;
        }
    }
    Ok(Ok((r, Json::obj().with("view", v).with("recipe", selected).with("enhanced", Json::Bool(preview.is_some())))))
}

fn need(data: Option<&P>) -> Hr<&P> {
    data.ok_or_else(|| Fail::new(404, "no ootrr data folder"))
}

pub fn view(game: Option<&P>, data: Option<&P>, enemy: &str) -> Hr<Out> {
    let base: String = ours_with(game, data, enemy)?;
    let p: PB = file_of(need(data)?, enemy);
    let rec: Json = match fs::read_to_string(&p) {
        Ok(text) => jn::parse(&text).map_err(|e| Fail::new(422, &format!("{}: {e}", p.display())))?,
        Err(e) if e.kind() == IK::NotFound => empty_recipe(enemy, &base),
        Err(e) => return Err(Fail::new(500, &format!("{} was not read: {e}", p.display()))),
    };
    check(game, data, &rec)
}

pub fn check(game: Option<&P>, data: Option<&P>, rec: &Json) -> Hr<Out> {
    edit(game, data, rec, None, false)
}

#[cfg(test)]
pub fn save(game: Option<&P>, data: Option<&P>, rec: &Json) -> Hr<Out> {
    edit(game, data, rec, None, true)
}

pub fn edit(game: Option<&P>, data: Option<&P>, rec: &Json, preview: Option<&[Json]>, saving: bool) -> Hr<Out> {
    let (r, a): (Rp, Json) = match checked(game, data, rec, preview, saving)? {
        Ok(x) => x,
        Err(b) => return Ok((422, b)),
    };
    if !saving {
        return Ok((200, a));
    }
    let d: &P = need(data)?;
    if let Some(f) = a.get("view").and_then(|v| v.get("refusal")).filter(|f| **f != Json::Null) {
        let f: Json = f.clone();
        return Ok((422, a.with("refusal", f)));
    }
    let p: PB = file_of(d, &r.enemy);
    let _g: MG<'static, ()> = crate::data_lock::hold();
    let same: bool = match fs::read_to_string(&p) {
        Ok(t) => rc::parse(&t).is_ok_and(|o| o == r),
        Err(e) if e.kind() == IK::NotFound => false,
        Err(e) => return Err(Fail::new(500, &format!("{} was not read: {e}", p.display()))),
    };
    if !same {
        let fail = |e: String| Fail::new(500, &format!("{} was not saved: {e}", p.display()));
        fs::create_dir_all(dir_of(d)).map_err(|e| fail(e.to_string()))?;
        crate::logic_win::write_atomic(&p, &rc::write(&r)).map_err(|e| fail(e.to_string()))?;
    }
    Ok((200, a))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub const SHIPPED: &str = include_str!("../../data/behaviors/Enemy_C_MoblinClub.json");

    pub fn game() -> Option<PB> {
        let p: PB = std::env::var_os(crate::opts::ENV).filter(|r| !r.is_empty()).map(PB::from)?;
        p.join("Pack").is_dir().then_some(p)
    }

    pub fn data(name: &str) -> PB {
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-fight-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(dir_of(&d)).unwrap();
        fs::write(file(&d), SHIPPED).unwrap();
        d
    }

    pub fn changed() -> Json {
        let mut r: Rp = rc::parse(SHIPPED).unwrap();
        r.changes.pop();
        jn::parse(&rc::write(&r)).unwrap()
    }

    fn refusal(j: &Json) -> &Json {
        j.get("refusal").unwrap_or_else(|| panic!("no refusal in {j}"))
    }

    #[test]
    fn feat_the_view_shows_both_levels_of_his_saved_fight() {
        let Some(g) = game() else {
            return;
        };
        let d: PB = data("view");
        let (st, a): Out = view(Some(&g), Some(&d), ENEMY).unwrap();
        let v: &Json = a.get("view").unwrap();
        let ids: Vec<&str> = v.get("levels").and_then(Json::as_arr).unwrap().iter().filter_map(|l| l.get("id").and_then(Json::as_str)).collect();
        println!("levels {ids:?}, refusal {}", v.get("refusal").unwrap());
        assert_eq!((st, ids.len() >= 2, ids.contains(&"fight"), ids.contains(&"swing"), v.get("refusal")), (200, true, true, true, Some(&Json::Null)));
        assert_eq!(v.get("enemy").and_then(Json::as_str), Some(ENEMY));
        assert_eq!(a.get("recipe"), Some(&jn::parse(SHIPPED).unwrap()));
        let t: std::time::Instant = std::time::Instant::now();
        let (st, _): Out = check(Some(&g), Some(&d), &changed()).unwrap();
        println!("one check took {} ms", t.elapsed().as_millis());
        assert_eq!(st, 200);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn feat_a_recipe_that_does_not_parse_is_refused_with_the_view_s_refusal_fields() {
        let d: PB = data("parse");
        let bad: Json = jn::parse(&format!(r#"{{"format": 3, "enemy": "{ENEMY}", "base": "{BASE}", "changes": []}}"#)).unwrap();
        for (st, a) in [check(None, Some(&d), &bad).unwrap(), save(None, Some(&d), &bad).unwrap()] {
            let f: &Json = refusal(&a);
            let keys: Vec<&str> = f.as_obj().unwrap().iter().map(|(k, _)| k.as_str()).collect();
            assert_eq!((st, f.get("kind").and_then(Json::as_str)), (422, Some("format")), "{a}");
            assert_eq!(keys, ["kind", "change", "card", "exit", "count", "text"]);
        }
        assert_eq!(fs::read_to_string(file(&d)).unwrap(), SHIPPED);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn feat_a_recipe_the_view_refuses_is_not_saved_and_the_old_file_stays() {
        let Some(g) = game() else {
            return;
        };
        let d: PB = data("refused");
        let mut r: Rp = rc::parse(SHIPPED).unwrap();
        r.changes.push(r.changes[0].clone());
        if let Some(rc::Change::Set { node: rc::Card::Node(n), .. }) = r.changes.last_mut() {
            n.guid = "00000000000000000000000000000000".to_string();
        }
        let bad: Json = jn::parse(&rc::write(&r)).unwrap();
        let (st, a): Out = save(Some(&g), Some(&d), &bad).unwrap();
        println!("refused: {}", refusal(&a));
        assert_eq!((st, refusal(&a).get("kind").is_some()), (422, true));
        assert_eq!(fs::read(file(&d)).unwrap(), SHIPPED.as_bytes());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn feat_a_saved_recipe_reads_back_equal_and_the_shipped_one_is_left_byte_equal() {
        let Some(g) = game() else {
            return;
        };
        let d: PB = data("save");
        let shipped: Json = jn::parse(SHIPPED).unwrap();
        assert_eq!(save(Some(&g), Some(&d), &shipped).unwrap().0, 200);
        assert_eq!(fs::read(file(&d)).unwrap(), SHIPPED.as_bytes());
        let c: Json = changed();
        assert_eq!(save(Some(&g), Some(&d), &c).unwrap().0, 200);
        let back: Out = view(Some(&g), Some(&d), ENEMY).unwrap();
        assert_eq!(rc::parse(&back.1.get("recipe").unwrap().to_string()).unwrap(), rc::parse(&c.to_string()).unwrap());
        assert!(fs::read_dir(dir_of(&d)).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().ends_with(".tmp")));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn feat_enhanced_preview_inherits_the_shared_feint_without_local_edits() {
        let Some(g) = game() else { return };
        let d: PB = data("shared-feint");
        let rec: Json = empty_recipe("Enemy_C_KnuckleWhite", "Enemy_IronKnuckle_White");
        for (paused, expected) in [(None, false), (Some(&[][..]), true), (None, false)] {
            let (status, result): Out = edit(Some(&g), Some(&d), &rec, paused, false).unwrap();
            assert_eq!(status, 200, "{result}");
            let view: &Json = result.get("view").unwrap();
            assert_eq!(view.get("refusal"), Some(&Json::Null));
            let behaviors: &[Json] = view.get("overview").and_then(|o| o.get("behaviors")).and_then(Json::as_arr).unwrap();
            assert_eq!(behaviors.iter().any(|b| b.get("card").and_then(Json::as_str) == Some("feint")), expected);
            let fight: &Json = view.get("levels").and_then(Json::as_arr).unwrap().iter().find(|l| l.get("id").and_then(Json::as_str) == Some("fight")).unwrap();
            let has_feint_invoke: bool = fight
                .get("cards")
                .and_then(Json::as_arr)
                .unwrap()
                .iter()
                .filter(|c| c.get("game_name").and_then(Json::as_str) == Some("ExecuteBSAInvokeActionVerbWithArgs"))
                .any(|c| {
                    c.get("fields")
                        .and_then(Json::as_arr)
                        .is_some_and(|fs| fs.iter().any(|f| f.get("key").and_then(Json::as_str) == Some("ActionVerbVariation") && f.get("value").and_then(Json::as_str) == Some("Feint")))
                });
            assert_eq!(has_feint_invoke, expected);
        }
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn feat_in_place_vanilla_enemy_normal_enhanced_normal_preview_round_trip() {
        let Some(g) = game() else { return };
        let d: PB = data("in-place-round-trip");
        let shipped_knuckle: &str = include_str!("../../data/behaviors/Enemy_IronKnuckle_White.json");
        fs::write(file_of(&d, "Enemy_IronKnuckle_White"), shipped_knuckle).unwrap();
        let (st0, opened): Out = view(Some(&g), Some(&d), "Enemy_IronKnuckle_White").unwrap();
        assert_eq!(st0, 200, "{opened}");
        let rec: Json = opened.get("recipe").unwrap().clone();
        assert_eq!(rec.get("enemy").and_then(Json::as_str), Some("Enemy_IronKnuckle_White"));
        assert_eq!(rec.get("base").and_then(Json::as_str), Some("Enemy_IronKnuckle_White"));
        let mut normal_views: Vec<Json> = Vec::new();
        for (paused, expected) in [(None, false), (Some(&[][..]), true), (None, false)] {
            let (status, result): Out = edit(Some(&g), Some(&d), &rec, paused, false).unwrap();
            assert_eq!(status, 200, "{result}");
            let v: &Json = result.get("view").unwrap();
            assert_eq!(v.get("refusal"), Some(&Json::Null));
            let behaviors: &[Json] = v.get("overview").and_then(|o| o.get("behaviors")).and_then(Json::as_arr).unwrap();
            let feint: Option<&Json> = behaviors.iter().find(|b| b.get("card").and_then(Json::as_str) == Some("feint"));
            assert_eq!(feint.is_some(), expected);
            if let Some(f) = feint {
                let keys: Vec<&str> = f.get("params").and_then(Json::as_arr).unwrap().iter().filter_map(|p| p.get("key").and_then(Json::as_str)).collect();
                assert_eq!(
                    keys,
                    [
                        "command",
                        "variation",
                        "chance",
                        "at",
                        "hold",
                        "hold_long",
                        "mode",
                        "slow_rate",
                        "close_within",
                        "close_weight",
                        "react_as",
                        "react_frames",
                        "react_on",
                        "cut",
                        "in_action_root",
                    ]
                );
            }
            let cards: &[Json] = v.get("behavior_cards").and_then(Json::as_arr).unwrap();
            assert_eq!(behaviors.iter().any(|b| b.get("card").and_then(Json::as_str) == Some("attack_chain")), expected);
            if !expected {
                let chain: &Json = cards.iter().find(|c| c.get("id").and_then(Json::as_str) == Some("attack_chain")).unwrap();
                let steps: &Json = chain.get("params").and_then(Json::as_arr).unwrap().iter().find(|p| p.get("key").and_then(Json::as_str) == Some("steps")).unwrap();
                assert_eq!(steps.get("type").and_then(Json::as_str), Some("str_list"));
                normal_views.push(v.clone());
            }
        }
        assert_eq!(normal_views[0], normal_views[1]);
        let (mob_st, mob_out): Out = view(Some(&g), Some(&d), "Enemy_Moblin_Club").unwrap();
        assert_eq!(mob_st, 200, "{mob_out}");
        assert_eq!(mob_out.get("view").and_then(|v| v.get("refusal")), Some(&Json::Null));
        assert_eq!(mob_out.get("recipe").and_then(|r| r.get("enemy")).and_then(Json::as_str), Some("Enemy_Moblin_Club"));
        assert_eq!(mob_out.get("recipe").and_then(|r| r.get("base")).and_then(Json::as_str), Some("Enemy_Moblin_Club"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn feat_saving_a_paused_edit_keeps_the_full_recipe_and_checks_both_modes() {
        let Some(g) = game() else { return };
        let d: PB = data("paused");
        let mut rec: Json = jn::parse(SHIPPED).unwrap();
        let delta: Json = jn::parse(r#"[{"op":"override","id":"shockwave","card":"shockwave_hitbox","values":{"hits_enemies":false}}]"#).unwrap();
        rec.put("enhanced", delta);
        let base_enh: Json = jn::parse(&rc::write(&resolve_enhanced(Some(&d), &rc::parse(SHIPPED).unwrap(), &[]).unwrap())).unwrap();
        let (status, saved): Out = edit(Some(&g), Some(&d), &rec, Some(&[Json::from("shockwave")]), true).unwrap();
        assert_eq!(status, 200, "{saved}");
        assert_eq!(saved.get("recipe"), Some(&base_enh));
        let back: Json = view(Some(&g), Some(&d), ENEMY).unwrap().1;
        assert_eq!(back.get("recipe"), Some(&rec));
        let full: Out = edit(Some(&g), Some(&d), &rec, Some(&[]), false).unwrap();
        assert_eq!(full.0, 200);
        assert_eq!(full.1.get("recipe"), Some(&jn::parse(&base_enh.pretty().replace("\"hits_enemies\": true", "\"hits_enemies\": false")).unwrap()));
        let bad: Json = jn::parse(&rec.to_string().replace("hits_enemies\":false", "unknown\":false")).unwrap();
        assert_eq!(save(Some(&g), Some(&d), &bad).unwrap().0, 422);
        assert_eq!(view(Some(&g), Some(&d), ENEMY).unwrap().1.get("recipe"), Some(&rec));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn feat_dinolfos_view_and_list_work() {
        let d: PB = data("dinolfos");
        fs::write(file_of(&d, "Enemy_C_Dinolfos"), include_str!("../../data/behaviors/Enemy_C_Dinolfos.json")).unwrap();
        let l: Json = list(None, Some(&d));
        let arr: &[Json] = l.get("enemies").and_then(Json::as_arr).unwrap();
        assert!(arr.len() >= 43, "expected >= 43 enemies, got {}", arr.len());
        let names: Vec<&str> = arr.iter().filter_map(|x| x.get("name").and_then(Json::as_str)).collect();
        let mut sorted: Vec<&str> = names.clone();
        sorted.sort();
        assert_eq!(names, sorted);
        let club: &Json = arr.iter().find(|x| x.get("enemy").and_then(Json::as_str) == Some(ENEMY)).unwrap();
        assert_eq!(club.get("has_recipe"), Some(&Json::Bool(true)));
        let dino: &Json = arr.iter().find(|x| x.get("enemy").and_then(Json::as_str) == Some("Enemy_C_Dinolfos")).unwrap();
        assert_eq!(dino.get("has_recipe"), Some(&Json::Bool(true)));
        let anubis: &Json = arr.iter().find(|x| x.get("enemy").and_then(Json::as_str) == Some("Enemy_C_Anubis")).unwrap();
        assert_eq!(anubis.get("has_recipe"), Some(&Json::Bool(false)));
        let Some(g) = game() else {
            let _ = fs::remove_dir_all(&d);
            return;
        };
        let (st, a): Out = view(Some(&g), Some(&d), "Enemy_C_Dinolfos").unwrap();
        let v: &Json = a.get("view").unwrap();
        assert_eq!((st, v.get("refusal")), (200, Some(&Json::Null)));
        assert_eq!(v.get("enemy_name").and_then(Json::as_str), Some("Dinolfos"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn feat_view_synthesizes_empty_v2_recipe_for_custom_enemy_without_file() {
        let Some(g) = game() else {
            return;
        };
        let d: PB = data("synth");
        for (enemy, base) in [("Enemy_C_Anubis", "Enemy_Anubis"), ("Enemy_C_KnuckleBlack", "Enemy_IronKnuckle_Black")] {
            assert!(!file_of(&d, enemy).exists());
            let (st, a): Out = view(Some(&g), Some(&d), enemy).unwrap();
            let v: &Json = a.get("view").unwrap();
            let r: &Json = a.get("recipe").unwrap();
            assert_eq!((st, v.get("refusal")), (200, Some(&Json::Null)), "{enemy}: {v}");
            assert_eq!(r.get("format"), Some(&Json::Int(2)));
            assert_eq!(r.get("enemy").and_then(Json::as_str), Some(enemy));
            assert_eq!(r.get("base").and_then(Json::as_str), Some(base));
            assert_eq!(r.get("changes").and_then(Json::as_arr).map(<[Json]>::len), Some(0));
            assert!(!file_of(&d, enemy).exists());
        }
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn feat_bases_lists_vanilla_enemies_and_excludes_customs() {
        let Some(g) = game() else {
            return;
        };
        let bs: Vec<BaseEntry> = bases(Some(&g));
        assert!(bs.len() >= 20, "expected >= 20 vanilla bases, got {}", bs.len());
        assert!(bs.iter().all(|b| b.id.starts_with("Enemy_") && !b.id.starts_with("Enemy_C_")));
        assert!(bs.iter().all(|b| !b.id.contains("_Dictionary") && !b.id.ends_with("_Haribote")));
        assert!(bs.windows(2).all(|w| w[0].id <= w[1].id));
        assert!(bs.iter().any(|b| b.id == BASE));
        let l: Json = list(Some(&g), None);
        assert!(l.get("bases").and_then(Json::as_arr).is_some_and(|a| a.len() == bs.len()));
        let rows: &[Json] = l.get("enemies").and_then(Json::as_arr).unwrap();
        let dict_row: &Json = rows.iter().find(|x| x.get("enemy").and_then(Json::as_str) == Some("Enemy_Amos_Dictionary")).unwrap();
        assert_eq!(dict_row.get("non_combat"), Some(&Json::Bool(true)));
        let ik_row: &Json = rows.iter().find(|x| x.get("enemy").and_then(Json::as_str) == Some("Enemy_IronKnuckle_White")).unwrap();
        assert_eq!(ik_row.get("non_combat"), Some(&Json::Bool(false)));
        assert_eq!(ik_row.get("family").and_then(Json::as_str), Some("Iron Knuckle"));
    }

    #[test]
    fn feat_create_validates_names_bases_duplicates_and_writes_v2_file() {
        let d: PB = data("create-val");
        assert_eq!(create(None, Some(&d), "BadName", BASE).unwrap_err().status, 400);
        assert_eq!(create(None, Some(&d), "Enemy_C_", BASE).unwrap_err().status, 400);
        assert_eq!(create(None, Some(&d), "Enemy_C_Bad-Name", BASE).unwrap_err().status, 400);
        assert_eq!(create(None, Some(&d), "Enemy_C_Valid", "../Enemy_Moblin").unwrap_err().status, 400);
        assert_eq!(create(None, Some(&d), "Enemy_C_Valid", "Enemy_C_MoblinClub").unwrap_err().status, 400);
        let Some(g) = game() else {
            let _ = fs::remove_dir_all(&d);
            return;
        };
        assert_eq!(create(Some(&g), Some(&d), "Enemy_C_BrandNew", "Enemy_DoesNotExist_999").unwrap_err().status, 400);
        assert_eq!(create(Some(&g), Some(&d), ENEMY, BASE).unwrap_err().status, 409);
        let (st, a): Out = create(Some(&g), Some(&d), "Enemy_C_BrandNew", BASE).unwrap();
        assert_eq!(st, 200);
        assert_eq!(a.get("ok"), Some(&Json::Bool(true)));
        assert_eq!(a.get("enemy").and_then(Json::as_str), Some("Enemy_C_BrandNew"));
        assert_eq!(a.get("base").and_then(Json::as_str), Some(BASE));
        assert_eq!(a.get("recipe").and_then(|r| r.get("format")), Some(&Json::Int(2)));
        assert!(a.get("view").and_then(|v| v.get("overview")).is_some());
        assert!(file_of(&d, "Enemy_C_BrandNew").is_file());
        assert_eq!(create(Some(&g), Some(&d), "Enemy_C_BrandNew", BASE).unwrap_err().status, 409);
        let _ = fs::remove_dir_all(&d);
    }
}
