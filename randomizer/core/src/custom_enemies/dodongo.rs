use crate::byml::{Byml as By, Node as Nd};
use crate::custom_enemies::pack::{self as pk, Made};
use crate::error::{Error as E, Res};
use crate::flow_locations::dict_id;
use crate::modpack::Pack;
use crate::pickup_pack::sizes::file_size;
use crate::pickup_pack::PACK_DICT;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::sarc::{self, Entry};
use crate::staging::Out;

pub const BASE: &str = "Enemy_Dodongo";
pub const CLASS: &str = "Enemy_C_Dodongo";
pub const SLOPE_DONOR: &str = "Enemy_Tektite_Red";
pub const SLOPE_DONOR_FILE: &str = "Game/FittingModelToSlopeParam/Enemy_Tektite_Red.game__component__FittingModelToSlopeParam.bgyml";
pub const SLOPE_KEY: &str = "FittingModelToSlopeRef";
pub const MAX_PITCH_DEG: f32 = 40.0;
pub const MAX_ROLL_DEG: f32 = 40.0;
pub const LERP_RATIO: f32 = 0.15;
pub const RAY_LEN: f32 = 3.0;
pub const RAY_Y_OFFSET: f32 = 1.0;

pub fn base_of(g: &str) -> Option<&'static str> {
    (g == CLASS).then_some(BASE)
}

pub fn sources() -> Vec<String> {
    vec![pk::pack_of(BASE), pk::pack_of(SLOPE_DONOR)]
}

pub fn placed(rf: &mut Romfs, outs: &[Out]) -> Res<Vec<&'static str>> {
    pk::placed_of(rf, outs, &[CLASS])
}

pub fn slope_file(class: &str) -> String {
    format!("Game/FittingModelToSlopeParam/{class}.game__component__FittingModelToSlopeParam.bgyml")
}

pub fn slope_param() -> Res<Vec<u8>> {
    let y: By = By {
        root: Nd::Map(vec![
            ("ApplyToPitch".to_string(), Nd::Bool(true)),
            ("ApplyToRoll".to_string(), Nd::Bool(true)),
            ("IsAllowStranding".to_string(), Nd::Bool(true)),
            ("IsDefaultEnable".to_string(), Nd::Bool(true)),
            ("IsDisableInEvent".to_string(), Nd::Bool(true)),
            ("LerpRatioUntilFit".to_string(), Nd::F32(LERP_RATIO)),
            ("MaxPitchDegree".to_string(), Nd::F32(MAX_PITCH_DEG)),
            ("MaxRollDegree".to_string(), Nd::F32(MAX_ROLL_DEG)),
            ("RayCastBoneName".to_string(), Nd::Str("Root".to_string())),
            ("RayCastLength".to_string(), Nd::F32(RAY_LEN)),
            ("RayCastStartPosYOffset".to_string(), Nd::F32(RAY_Y_OFFSET)),
        ]),
        version: 7,
        big: false,
    };
    y.write()
}

pub fn build(base: &[Entry], from: &str, class: &str) -> Res<Vec<Entry>> {
    let own: String = pk::actor_file(class);
    let sf: String = slope_file(class);
    if base.iter().any(|e| e.name == own || e.name == sf) {
        return Err(E::Msg(format!("dodongo: {from} already holds {class} files")));
    }
    let mut out: Vec<Entry> = base.to_vec();
    out.push(Entry { name: sf.clone(), data: slope_param()? });
    out.push(Entry { name: own, data: pk::actor_param_with(from, &[(SLOPE_KEY, format!("?{sf}"))])? });
    Ok(out)
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst) -> Res<Made> {
    if rf.has(&pk::pack_of(CLASS))? {
        return Err(E::Msg(format!("dodongo: the game already ships {CLASS}")));
    }
    let bz: Vec<u8> = pk::read_z(rf, have, &pk::pack_of(BASE))?;
    let braw: Vec<u8> = rf.zs.decompress(&bz)?;
    let base: Vec<Entry> = sarc::parse(&braw)?;
    let pid: u32 = dict_id(&bz).unwrap_or(PACK_DICT);
    let dz: Vec<u8> = pk::read_z(rf, have, &pk::pack_of(SLOPE_DONOR))?;
    let draw: Vec<u8> = rf.zs.decompress(&dz)?;
    let donor: Vec<Entry> = sarc::parse(&draw)?;
    let dlen: usize = donor.iter().find(|e| e.name == SLOPE_DONOR_FILE).ok_or_else(|| E::Msg(format!("dodongo: {SLOPE_DONOR} has no {SLOPE_DONOR_FILE}")))?.data.len();
    let mut near: Vec<(String, usize)> = base.iter().map(|e| (e.name.clone(), e.data.len())).collect();
    near.push((SLOPE_DONOR_FILE.to_string(), dlen));
    let es: Vec<Entry> = build(&base, BASE, CLASS)?;
    let raw: Vec<u8> = sarc::write(&es)?;
    let mut m: Made = Made::default();
    let own: String = pk::actor_file(CLASS);
    let sf: String = slope_file(CLASS);
    let own_len: usize = es.iter().find(|e| e.name == own).ok_or(E::Format("dodongo: missing actor file"))?.data.len();
    let sf_len: usize = es.iter().find(|e| e.name == sf).ok_or(E::Format("dodongo: missing slope file"))?.data.len();
    m.sizes.push((own, file_size(rst, &near, &pk::actor_file(CLASS), own_len)?));
    m.sizes.push((sf.clone(), file_size(rst, &near, &sf, sf_len)?));
    pk::packed(&mut m, CLASS, &raw, pid)?;
    let mut t: pk::Tables = pk::Tables::load(rf, have)?;
    pk::rows(&mut t.info, &mut t.game, BASE, CLASS, braw.len(), raw.len())?;
    pk::tags(&mut t.tag, BASE, CLASS)?;
    t.outs(&mut m.outs)?;
    Ok(m)
}

pub fn write(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>, placed: &[&str]) -> Res<usize> {
    if !placed.contains(&CLASS) {
        return Ok(0);
    }
    pk::write_staged(rf, pk, rst, "dodongo: missing size table", stage)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rsizetable;

    #[test]
    fn feat_dodongo_clone_adds_four_foot_slope_alignment() {
        let base: Vec<Entry> = vec![Entry { name: pk::actor_file(BASE), data: pk::actor_param(BASE).unwrap() }];
        let es: Vec<Entry> = build(&base, BASE, CLASS).unwrap();
        let own: &Entry = es.iter().find(|e| e.name == pk::actor_file(CLASS)).unwrap();
        let ay: By = By::parse(&own.data).unwrap();
        let expected_ref: String = format!("?{}", slope_file(CLASS));
        assert_eq!(ay.root.get("Components").and_then(|c| c.get(SLOPE_KEY)).and_then(Nd::as_str), Some(expected_ref.as_str()));
        let sf: &Entry = es.iter().find(|e| e.name == slope_file(CLASS)).unwrap();
        let sy: By = By::parse(&sf.data).unwrap();
        assert_eq!(sy.root.get("ApplyToPitch"), Some(&Nd::Bool(true)));
        assert_eq!(sy.root.get("ApplyToRoll"), Some(&Nd::Bool(true)));
        assert_eq!(sy.root.get("RayCastBoneName").and_then(Nd::as_str), Some("Root"));
        assert_eq!(sy.root.get("MaxPitchDegree"), Some(&Nd::F32(MAX_PITCH_DEG)));
        assert_eq!(sy.root.get("MaxRollDegree"), Some(&Nd::F32(MAX_ROLL_DEG)));
    }

    #[test]
    fn feat_dodongo_stage_builds_and_sizes_from_romfs() {
        let Some(root) = std::env::var_os("OOTRR_ROMFS").map(std::path::PathBuf::from).filter(|p| p.is_dir()) else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let rst: Rst = rsizetable::load(&mut rf).unwrap();
        let made: Made = stage(&mut rf, &|_| None, &rst).unwrap();
        assert!(made.outs.iter().any(|o| o.path == pk::pack_of(CLASS)));
        assert!(made.sizes.iter().any(|(p, _)| p == &slope_file(CLASS)));
        assert!(made.sizes.iter().any(|(p, _)| p == &pk::pack_of(CLASS)));
    }
}
