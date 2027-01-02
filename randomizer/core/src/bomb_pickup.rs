use crate::byml::{Byml, Node};
use crate::error::{Error, Res};
use crate::pickup_pack::kit::AT_MAX;
use crate::romfs::Romfs;
use crate::sarc;
use crate::staging::{rewrite, Out};

const ACTORS: [&str; 5] = ["Obj_Bomb", "Obj_ArrowBundle_Small", "Obj_ArrowBundle_Medium", "Obj_ArrowBundle_Large", "Obj_DekuSeed"];

fn param_of(actor: &str) -> String {
    format!("Component/PouchContentParam/{actor}.game__component__PouchContentParam.bgyml")
}

fn quiet_in(raw: &[u8], param: &str) -> Res<(Vec<u8>, bool)> {
    let mut es: Vec<sarc::Entry> = sarc::parse(raw)?;
    let mut hit: bool = false;
    for e in es.iter_mut().filter(|e| e.name == param) {
        let mut y: Byml = Byml::parse(&e.data)?;
        if y.root.get(AT_MAX) == Some(&Node::Bool(true)) {
            y.root.set(AT_MAX, Node::Bool(false));
            e.data = y.write()?;
            hit = true;
        }
    }
    Ok((sarc::write(&es)?, hit))
}

fn stage_actor(rf: &mut Romfs, actor: &str) -> Res<Out> {
    let param: String = param_of(actor);
    let mut hit: bool = false;
    let o: Out = rewrite(rf, &crate::pickup_pack::pack_of(actor), |raw| {
        let (b, h): (Vec<u8>, bool) = quiet_in(raw, &param)?;
        hit = h;
        Ok(b)
    })?;
    if !hit {
        return Err(Error::Msg(format!("bomb pickup: {param} no longer plays the get event at a full pouch, the game files may have changed")));
    }
    Ok(o)
}

pub fn stage_all(rf: &mut Romfs) -> Res<Vec<Out>> {
    ACTORS.iter().map(|a| stage_actor(rf, a)).collect()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf as PB;

    use super::*;

    #[test]
    fn every_shipped_bomb_and_arrow_pickup_is_quieted_without_growing_any_file() {
        let p: PB = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return;
        }
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        let outs: Vec<Out> = stage_all(&mut rf).unwrap();
        assert_eq!(outs.len(), ACTORS.len());
        for (a, o) in ACTORS.iter().zip(&outs) {
            assert_eq!(o.path, crate::pickup_pack::pack_of(a));
            let es: Vec<sarc::Entry> = sarc::parse(&rf.read_zs(&o.path).unwrap()).unwrap();
            let name: String = param_of(a);
            let before: &sarc::Entry = sarc::get(&es, &name).unwrap_or_else(|| panic!("{a} has no {name}"));
            assert_eq!(Byml::parse(&before.data).unwrap().root.get(AT_MAX), Some(&Node::Bool(true)), "{a}");
            assert!(o.new <= o.old, "{a} grew from {} to {}", o.old, o.new);
            let raw: Vec<u8> = rf.zs.decompress(&o.z).unwrap();
            assert!(!quiet_in(&raw, &name).unwrap().1, "{a}");
            let after: Vec<sarc::Entry> = sarc::parse(&raw).unwrap();
            assert_eq!(after.len(), es.len(), "{a}");
            let q: &sarc::Entry = sarc::get(&after, &name).unwrap();
            assert!(q.data.len() <= before.data.len(), "{a}");
            assert_eq!(Byml::parse(&q.data).unwrap().root.get(AT_MAX), Some(&Node::Bool(false)), "{a}");
            for e in es.iter().filter(|e| e.name != name) {
                assert_eq!(sarc::get(&after, &e.name).map(|x| &x.data), Some(&e.data), "{a} {}", e.name);
            }
        }
    }
}
