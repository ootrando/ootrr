use crate::custom_enemies::pack::{self as pk, Made};
use crate::error::{Error as E, Res};
use crate::fight::apply as fa;
use crate::fight::recipe::{parse, Recipe};
use crate::modpack::Pack;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::staging::Out;

pub const BASE: &str = "Enemy_Moblin_Club";
pub const CLASS: &str = "Enemy_C_MoblinClub";
pub const KIND: &str = CLASS;
const RECIPE: &str = include_str!("../../../../data/fights/Enemy_C_MoblinClub.json");

pub fn base_of(g: &str) -> Option<&'static str> {
    (g == CLASS).then_some(BASE)
}

pub fn placed(rf: &mut Romfs, outs: &[Out]) -> Res<Vec<&'static str>> {
    pk::placed_of(rf, outs, &[CLASS])
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst) -> Res<Made> {
    let r: Recipe = parse(RECIPE).map_err(|e| E::Msg(format!("club moblin recipe: {e}")))?;
    let (m, notes): (Made, Vec<fa::Note>) = fa::stage(rf, have, rst, &r).map_err(|f| E::Msg(f.to_string()))?;
    if !notes.is_empty() {
        return Err(E::Msg(format!("club moblin recipe: unexpected notes: {notes:?}")));
    }
    Ok(m)
}

pub fn write(rf: &mut Romfs, pack: &Pack, rst: &mut Option<Rst>, classes: &[&str]) -> Res<usize> {
    if !classes.contains(&CLASS) {
        return Ok(0);
    }
    pk::write_staged(rf, pack, rst, "club moblin: no size table", stage)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rsizetable;

    fn game() -> Option<Romfs> {
        let Ok(root) = std::env::var("OOTRR_ROMFS") else {
            eprintln!("OOTRR_ROMFS is not set: this game-file test is skipped");
            return None;
        };
        Some(Romfs::open(std::path::Path::new(&root)).unwrap())
    }

    #[test]
    fn club_moblin_recipe_parses_and_stages_for_class_only() {
        assert_eq!(base_of(CLASS), Some(BASE));
        assert_eq!(base_of(BASE), None);
        let r: Recipe = parse(RECIPE).unwrap();
        assert_eq!((r.enemy.as_str(), r.base.as_str()), (CLASS, BASE));
        let Some(mut rf) = game() else { return };
        let rst: Rst = rsizetable::load(&mut rf).unwrap();
        let none = |_: &str| -> Option<Vec<u8>> { None };
        let m: Made = stage(&mut rf, &none, &rst).unwrap();
        assert!(m.outs.iter().any(|o| o.path == pk::pack_of(CLASS)));
        assert!(!m.outs.iter().any(|o| o.path == pk::pack_of(BASE)));
        let dir: std::path::PathBuf = std::env::temp_dir().join("ootrr-moblin-club-t16-empty");
        let _ = std::fs::remove_dir_all(&dir);
        let pack: Pack = Pack::begin(&dir, "0100000000000000", "empty").unwrap();
        let mut opt: Option<Rst> = Some(rst);
        assert_eq!(write(&mut rf, &pack, &mut opt, &[]).unwrap(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
