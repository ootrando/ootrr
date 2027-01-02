use crate::custom_enemies::pack::{self as pk, Made};
use crate::error::{Error as E, Res};
use crate::fight::apply as fa;
use crate::fight::recipe::{parse, Layers, Recipe};
use crate::modpack::Pack;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::staging::Out;

pub const BASE: &str = "Enemy_Dodongo";
pub const CLASS: &str = "Enemy_C_Dodongo";
pub const SLOPE_DONOR: &str = "Enemy_Tektite_Red";
pub const SLOPE_KEY: &str = "FittingModelToSlopeRef";
pub const MAX_PITCH_DEG: f32 = 40.0;
pub const MAX_ROLL_DEG: f32 = 40.0;
pub const LERP_RATIO: f32 = 0.15;
pub const RAY_LEN: f32 = 3.0;
pub const RAY_Y_OFFSET: f32 = 1.0;
const RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_Dodongo.json");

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

#[cfg(test)]
pub fn slope_param() -> Res<Vec<u8>> {
    use crate::byml::{Byml as By, Node as Nd};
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

pub fn stage_with(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, layers: &Layers) -> Res<Made> {
    let r: Recipe = parse(RECIPE).map_err(|e| E::Msg(format!("dodongo recipe: {e}")))?;
    let r: Recipe = layers.resolve(&r).map_err(|e| E::Msg(e.to_string()))?;
    let (m, _notes): (Made, Vec<fa::Note>) = fa::stage_layers(rf, have, rst, &r, layers).map_err(|f| E::Msg(f.to_string()))?;
    Ok(m)
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst) -> Res<Made> {
    stage_with(rf, have, rst, &Layers::default())
}

pub fn write(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>, placed: &[&str], layers: &Layers) -> Res<(usize, Vec<fa::StageRecord>)> {
    if !placed.contains(&CLASS) {
        return Ok((0, Vec::new()));
    }
    pk::write_staged_records(rf, pk, rst, "dodongo: missing size table", |rf, have, t| stage_with(rf, have, t, layers))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::byml::{Byml as By, Node as Nd};
    use crate::rsizetable;
    use crate::sarc::{self, Entry};

    #[test]
    fn feat_dodongo_clone_adds_four_foot_slope_alignment() {
        let r: Recipe = parse(RECIPE).unwrap();
        assert_eq!((r.enemy.as_str(), r.base.as_str()), (CLASS, BASE));
        let Some(root) = std::env::var_os("OOTRR_ROMFS").map(std::path::PathBuf::from).filter(|p| p.is_dir()) else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let rst: Rst = rsizetable::load(&mut rf).unwrap();
        let made: Made = stage(&mut rf, &|_| None, &rst).unwrap();
        let out: &Out = made.outs.iter().find(|o| o.path == pk::pack_of(CLASS)).unwrap();
        let es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&out.z).unwrap()).unwrap();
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
        assert_eq!(sy.root.get("LerpRatioUntilFit"), Some(&Nd::F32(LERP_RATIO)));
        assert_eq!(sy.root.get("RayCastLength"), Some(&Nd::F32(RAY_LEN)));
        assert_eq!(sy.root.get("RayCastStartPosYOffset"), Some(&Nd::F32(RAY_Y_OFFSET)));
        let perc: &Entry = es.iter().find(|e| e.name.contains("PerceptionReceiverParam/Enemy_C_Dodongo")).unwrap();
        let py: By = By::parse(&perc.data).unwrap();
        let sp: &Nd = py.root.get("SightParam").unwrap();
        assert_eq!(sp.get("DiscoverVerticalRangeMax"), Some(&Nd::F32(6.0)));
        assert_eq!(sp.get("DiscoverVerticalRangeMin"), Some(&Nd::F32(-6.0)));
        assert_eq!(sp.get("TrackVerticalRangeMax"), Some(&Nd::F32(10.0)));
        assert_eq!(sp.get("TrackVerticalRangeMin"), Some(&Nd::F32(-10.0)));
        let atk: &Entry = es.iter().find(|e| e.name.ends_with(".action.basicattack.module.ainb") && e.name != "AI/Dodongo.action.basicattack.module.ainb").unwrap();
        let a: crate::ainb::Ainb = crate::ainb::Ainb::parse(&atk.data).unwrap();
        let casts: Vec<usize> = a.find_els("QueryPhysicsCastShapeEntitySphereWithLayerHitMask");
        assert!(!casts.is_empty());
        for i in casts {
            let g: usize = a.find_in(i, 2, "Radius").unwrap();
            let b: [u8; 4] = a.input(2, g).unwrap().val.as_slice().try_into().unwrap();
            let v: f32 = f32::from_le_bytes(b);
            assert!((v - 0.35).abs() < 1e-5, "got {v}");
            let mg: usize = a.find_in(i, 0, "LayerHitMaskEntity").unwrap();
            let mb: [u8; 4] = a.input(0, mg).unwrap().val.as_slice().try_into().unwrap();
            assert_eq!(i32::from_le_bytes(mb), 0);
        }
    }

    #[test]
    fn feat_dodongo_stage_builds_and_sizes_from_romfs() {
        let Some(root) = std::env::var_os("OOTRR_ROMFS").map(std::path::PathBuf::from).filter(|p| p.is_dir()) else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut rst: Rst = rsizetable::load(&mut rf).unwrap();
        let made: Made = stage(&mut rf, &|_| None, &rst).unwrap();
        assert!(made.outs.iter().any(|o| o.path == pk::pack_of(CLASS)));
        assert!(!made.outs.iter().any(|o| o.path == pk::pack_of(BASE)));
        assert!(made.sizes.iter().any(|(p, _)| p == &slope_file(CLASS)));
        assert!(made.sizes.iter().any(|(p, _)| p == &pk::pack_of(CLASS)));
        assert!(pk::sized(&mut rf, &mut rst, &made).unwrap() >= made.sizes.len());
    }
}
