use crate::byml::{Byml, Node};
use crate::difficulty::ambush::text;
use crate::difficulty::banc_rails::edit_static;
use crate::error::Res;
use crate::qol::Have;
use crate::romfs::Romfs;
use crate::staging::Out;

pub const SPAWNER: &str = "RollingRockSpawnActor_DeathMountainTrail";
pub const FIELD: &str = "SpawnTime";
pub const MAP: &str = "DeathMountainTrail_Adult";

pub fn file(map: &str, kind: &str) -> String {
    format!("Banc/DeathMountainTrail/{map}_{kind}.bcett.byml.zs")
}

pub fn halve(y: &mut Byml) -> usize {
    let mut n: usize = 0;
    let acts: &mut Vec<Node> = match y.root.get_mut("Actors").and_then(|a| a.as_arr_mut()) {
        Some(a) => a,
        None => return 0,
    };
    for a in acts.iter_mut() {
        if !text(a, "Gyaml").starts_with(SPAWNER) {
            continue;
        }
        if let Some(Node::F32(t)) = a.get_mut("Dynamic").and_then(|d| d.get_mut(FIELD)) {
            *t /= 2.0;
            n += 1;
        }
    }
    n
}

pub fn stage(rf: &mut Romfs, have: Have) -> Res<Vec<Out>> {
    let path: String = file(MAP, "Static");
    Ok(vec![edit_static(rf, have, &path, |y, _| {
        halve(y);
        Ok(())
    })?])
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf as PB;

    use super::*;

    fn dump() -> Option<PB> {
        std::env::var("OOTRR_ROMFS").ok().map(PB::from).filter(|p| p.join("Banc").is_dir())
    }

    fn none(_: &str) -> Option<Vec<u8>> {
        None
    }

    fn times(y: &Byml) -> Vec<f32> {
        let mut v: Vec<f32> = Vec::new();
        for a in y.root.get("Actors").and_then(|a| a.as_arr()).unwrap_or(&[]) {
            if let Some(Node::F32(t)) = a.get("Dynamic").and_then(|d| d.get(FIELD)) {
                if text(a, "Gyaml").starts_with(SPAWNER) {
                    v.push(*t);
                }
            }
        }
        v
    }

    #[test]
    fn feat_boulders_spawners_halve_on_adult_trail() {
        let Some(root) = dump() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let outs: Vec<Out> = stage(&mut rf, &none).unwrap();
        assert_eq!(outs.len(), 1);
        let o: &Out = &outs[0];
        let was: Byml = Byml::parse(&rf.zs.decompress(&rf.read(&o.path).unwrap()).unwrap()).unwrap();
        let now: Byml = Byml::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
        let before: Vec<f32> = times(&was);
        let after: Vec<f32> = times(&now);
        assert_eq!(before.len(), 2);
        assert_eq!(before.len(), after.len());
        for (b, a) in before.iter().zip(&after) {
            assert_eq!(*a, b / 2.0);
        }
    }
}
