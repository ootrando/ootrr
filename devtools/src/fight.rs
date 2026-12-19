use std::fs;
use std::io::ErrorKind as IK;
use std::path::{Path as P, PathBuf as PB};
use std::sync::MutexGuard as MG;

use ootrr_core::custom_enemies::pack as pk;
use ootrr_core::error::Res;
use ootrr_core::fight::cards::{Cards as Cs, Names as Nm};
use ootrr_core::fight::recipe::{self as rc, Recipe as Rp};
use ootrr_core::fight::view::{self as fv, Inputs as In};
use ootrr_core::json::{self as jn, Json};
use ootrr_core::romfs::Romfs as Rf;
use ootrr_core::sarc::{self as sr, Entry as En};
use ootrr_web::error::{Fail, Hr};

pub const ENEMY: &str = "Enemy_C_MoblinClub";
pub const BASE: &str = "Enemy_Moblin_Club";

pub type Out = (u16, Json);

fn other() -> Fail {
    Fail::bad(&format!("only {ENEMY} on {BASE} has a fight page"))
}

pub fn ours(enemy: &str) -> Hr<()> {
    if enemy == ENEMY { Ok(()) } else { Err(other()) }
}

pub(crate) fn file(data: &P) -> PB {
    data.join("fights").join(format!("{ENEMY}.json"))
}

fn look(game: &P, r: &Rp) -> Res<Json> {
    let mut rf: Rf = Rf::open(game)?;
    let pack: Vec<En> = sr::parse(&rf.read_zs(&pk::pack_of(BASE))?)?;
    let asb: Vec<u8> = rf.read_zs(&format!("AS/{BASE}.root.asb.zs"))?;
    let (cs, nm): (Cs, Nm) = (Cs::load()?, Nm::load()?);
    Ok(fv::view(&In { pack: &pack, recipe: r, cards: &cs, names: &nm, asb: Some(&asb) }, &mut rf))
}

fn checked(game: Option<&P>, rec: &Json) -> Hr<Result<(Rp, Json), Json>> {
    if rec.get("enemy").and_then(Json::as_str) != Some(ENEMY) || rec.get("base").and_then(Json::as_str) != Some(BASE) {
        return Err(other());
    }
    let r: Rp = match rc::parse(&rec.to_string()) {
        Ok(r) => r,
        Err(f) => return Ok(Err(Json::obj().with("refusal", f.json()))),
    };
    let g: &P = game.ok_or_else(|| Fail::new(409, "the fight page reads the game from one folder or package: open it without an update"))?;
    let v: Json = look(g, &r)?;
    Ok(Ok((r, Json::obj().with("view", v).with("recipe", rec.clone()))))
}

fn need(data: Option<&P>) -> Hr<&P> {
    data.ok_or_else(|| Fail::new(404, "no ootrr data folder"))
}

pub fn view(game: Option<&P>, data: Option<&P>, enemy: &str) -> Hr<Out> {
    ours(enemy)?;
    let p: PB = file(need(data)?);
    let text: String = fs::read_to_string(&p).map_err(|e| Fail::new(404, &format!("{} was not read: {e}", p.display())))?;
    let rec: Json = jn::parse(&text).map_err(|e| Fail::new(422, &format!("{}: {e}", p.display())))?;
    check(game, &rec)
}

pub fn check(game: Option<&P>, rec: &Json) -> Hr<Out> {
    Ok(match checked(game, rec)? {
        Ok((_, a)) => (200, a),
        Err(b) => (422, b),
    })
}

pub fn save(game: Option<&P>, data: Option<&P>, rec: &Json) -> Hr<Out> {
    let d: &P = need(data)?;
    let (r, a): (Rp, Json) = match checked(game, rec)? {
        Ok(x) => x,
        Err(b) => return Ok((422, b)),
    };
    if let Some(f) = a.get("view").and_then(|v| v.get("refusal")).filter(|f| **f != Json::Null) {
        let f: Json = f.clone();
        return Ok((422, a.with("refusal", f)));
    }
    let p: PB = file(d);
    let _g: MG<'static, ()> = crate::data_lock::hold();
    let same: bool = match fs::read_to_string(&p) {
        Ok(t) => rc::parse(&t).is_ok_and(|o| o == r),
        Err(e) if e.kind() == IK::NotFound => false,
        Err(e) => return Err(Fail::new(500, &format!("{} was not read: {e}", p.display()))),
    };
    if !same {
        let fail = |e: String| Fail::new(500, &format!("{} was not saved: {e}", p.display()));
        fs::create_dir_all(d.join("fights")).map_err(|e| fail(e.to_string()))?;
        crate::logic_win::write_atomic(&p, &rc::write(&r)).map_err(|e| fail(e.to_string()))?;
    }
    Ok((200, a))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub const SHIPPED: &str = include_str!("../../data/fights/Enemy_C_MoblinClub.json");

    pub fn game() -> Option<PB> {
        let p: PB = std::env::var_os(crate::opts::ENV).filter(|r| !r.is_empty()).map(PB::from)?;
        p.join("Pack").is_dir().then_some(p)
    }

    pub fn data(name: &str) -> PB {
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-fight-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("fights")).unwrap();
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
        assert_eq!((st, ids, v.get("refusal")), (200, vec!["fight", "swing"], Some(&Json::Null)));
        assert_eq!(v.get("enemy").and_then(Json::as_str), Some(ENEMY));
        assert_eq!(a.get("recipe"), Some(&jn::parse(SHIPPED).unwrap()));
        let t: std::time::Instant = std::time::Instant::now();
        let (st, _): Out = check(Some(&g), &changed()).unwrap();
        println!("one check took {} ms", t.elapsed().as_millis());
        assert_eq!(st, 200);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn feat_a_recipe_that_does_not_parse_is_refused_with_the_view_s_refusal_fields() {
        let d: PB = data("parse");
        let bad: Json = jn::parse(&format!(r#"{{"format": 2, "enemy": "{ENEMY}", "base": "{BASE}", "changes": []}}"#)).unwrap();
        for (st, a) in [check(None, &bad).unwrap(), save(None, Some(&d), &bad).unwrap()] {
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
        assert!(fs::read_dir(d.join("fights")).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().ends_with(".tmp")));
        let _ = fs::remove_dir_all(&d);
    }
}
