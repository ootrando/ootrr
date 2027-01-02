use crate::error::Res;
use crate::pickup_pack::lift::Lifts;
use crate::slice::data::Data;

pub fn name_for(fake: &str) -> String {
    format!("{fake}_Obj")
}

pub fn lift(d: &Data, lifts: &mut Lifts, look: &str, actor: &str) -> Res<f32> {
    let tier: Option<&str> = d.item(look).is_some_and(|i| !i.tiers.is_empty()).then_some(actor);
    match crate::slice::key_spots::resolve(d, look, tier) {
        Ok(p) => Ok(lifts.pack(&p.pack)?.unwrap_or(0.0)),
        Err(_) => Ok(0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::byml::Byml;

    #[test]
    fn an_ice_trap_is_raised_like_the_placed_item_it_looks_like() {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return;
        }
        let mut rf: crate::romfs::Romfs = crate::romfs::Romfs::open(&p).unwrap();
        let info: Byml = rf.read_byml(crate::pickup_pack::rows::ACTOR_INFO).unwrap();
        let d: Data = Data::load().unwrap();
        let mut lifts: Lifts = Lifts::new(&rf, &info).unwrap();
        for (look, pack) in [("Small Key (Fire Temple)", "Obj_SmallKey_FireTemple"), ("Map (Fire Temple)", "Obj_Map_FireTemple")] {
            let actor: String = d.item(look).and_then(|i| i.actor.clone()).unwrap();
            let got: f32 = lift(&d, &mut lifts, look, &actor).unwrap();
            assert_eq!(got, lifts.pack(pack).unwrap().unwrap_or(0.0), "{look}");
        }
        assert!(lifts.pack("Obj_Map_FireTemple").unwrap().is_some());
    }
}
