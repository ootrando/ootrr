use crate::custom_enemies::pack as pk;
use crate::error::{Error as E, Res};
use crate::fight::apply as fa;
use crate::fight::recipe::{parse, Change, Layers, Recipe};
use crate::json::Json;
use crate::modpack::Pack;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::staging::Out;

pub const BASE: &str = "Enemy_Gibdo";
pub const CLASS: &str = "Enemy_C_BombchuGibdo";

const RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_BombchuGibdo.json");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub donor_project: String,
    pub donor_fmdb: String,
    pub ridable_bone: String,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            donor_project: "Npc_Hylia_WN_008".to_string(),
            donor_fmdb: "Npc_Hylia_WN_008".to_string(),
            ridable_bone: "Root".to_string(),
        }
    }
}

impl Config {
    pub fn validate(&self) -> Res<()> {
        for (name, val) in [("donor_project", &self.donor_project), ("donor_fmdb", &self.donor_fmdb), ("ridable_bone", &self.ridable_bone)] {
            if val.is_empty() || val.contains('/') || val.contains('\\') || val.contains("..") {
                return Err(E::Msg(format!("bombchu gibdo config: invalid {name} '{val}'")));
            }
        }
        Ok(())
    }

    pub fn to_json(&self) -> Json {
        Json::obj()
            .with("donor_project", self.donor_project.as_str().into())
            .with("donor_fmdb", self.donor_fmdb.as_str().into())
            .with("ridable_bone", self.ridable_bone.as_str().into())
    }

    pub fn from_json(j: &Json) -> Res<Config> {
        let entries: &[(String, Json)] = j.as_obj().ok_or_else(|| E::Msg("bombchu gibdo config: root must be a JSON object".to_string()))?;
        let mut cfg: Config = Config::default();
        for (k, v) in entries {
            let s: &str = v.as_str().ok_or_else(|| E::Msg(format!("bombchu gibdo config: {k} must be a string")))?;
            match k.as_str() {
                "donor_project" => cfg.donor_project = s.to_string(),
                "donor_fmdb" => cfg.donor_fmdb = s.to_string(),
                "ridable_bone" => cfg.ridable_bone = s.to_string(),
                other => return Err(E::Msg(format!("bombchu gibdo config: unknown field '{other}'"))),
            }
        }
        cfg.validate()?;
        Ok(cfg)
    }
}

pub fn base_of(g: &str) -> Option<&'static str> {
    (g == CLASS).then_some(BASE)
}

pub fn placed(rf: &mut Romfs, outs: &[Out]) -> Res<Vec<&'static str>> {
    pk::placed_of(rf, outs, &[CLASS])
}

fn set_val(values: &mut Vec<(String, Json)>, key: &str, val: Json) {
    if let Some(pair) = values.iter_mut().find(|(k, _)| k == key) {
        pair.1 = val;
    } else {
        values.push((key.to_string(), val));
    }
}

pub fn recipe_for(cfg: &Config) -> Res<Recipe> {
    cfg.validate()?;
    let mut r: Recipe = parse(RECIPE).map_err(|e| E::Msg(format!("bombchu gibdo recipe: {e}")))?;
    for ch in &mut r.changes {
        if let Change::Behavior { card, values, .. } = ch
            && card == "retarget_npc_model"
        {
            set_val(values, "donor_project", Json::from(cfg.donor_project.as_str()));
            set_val(values, "donor_fmdb", Json::from(cfg.donor_fmdb.as_str()));
            set_val(values, "ridable_new_bone", Json::from(cfg.ridable_bone.as_str()));
        }
    }
    Ok(r)
}

pub fn stage_with(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, cfg: &Config, layers: &Layers) -> Res<pk::Made> {
    let r: Recipe = recipe_for(cfg)?;
    let r: Recipe = layers.resolve(&r).map_err(|e| E::Msg(e.to_string()))?;
    let (m, _notes): (pk::Made, Vec<fa::Note>) = fa::stage_layers(rf, have, rst, &r, layers).map_err(|f| E::Msg(f.to_string()))?;
    Ok(m)
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, cfg: &Config) -> Res<pk::Made> {
    stage_with(rf, have, rst, cfg, &Layers::default())
}

pub fn write(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>, classes: &[&str], layers: &Layers) -> Res<(usize, Vec<fa::StageRecord>)> {
    if !classes.contains(&CLASS) {
        return Ok((0, Vec::new()));
    }
    pk::write_staged_records(rf, pk, rst, "bombchu gibdo: no size table", |rf, have, t| stage_with(rf, have, t, &Config::default(), layers))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::byml::{Byml, Node};
    use crate::custom_enemies::kit;
    use crate::pickup_pack::rows::{self, ACTOR_INFO};
    use crate::sarc::Entry;
    use std::path::PathBuf as PB;

    #[test]
    fn bombchu_gibdo_is_hand_only_and_excluded_from_random_pool() {
        let d: &crate::enemy_rando::data::Data = crate::enemy_rando::data::data().unwrap();
        assert!(!d.can_be_randomly_placed(CLASS));
        assert!(d.can_be_hand_placed(CLASS));
        assert!(!d.placeable().iter().any(|k| k.id == CLASS));
        assert!(!crate::enemy_rando::plan::eligible_kinds(d, None).iter().any(|k| k.id == CLASS));
    }

    #[test]
    fn bombchu_gibdo_stages_strips_lookik_and_syncs_actor_info() {
        let Some(dir) = ootrr_game::test_romfs::env_os().map(PB::from) else { return };
        if !dir.is_dir() {
            return;
        }
        let mut rf: Romfs = Romfs::open(&dir).unwrap();
        let rst: Rst = crate::rsizetable::load(&mut rf).unwrap();
        let m: pk::Made = stage(&mut rf, &|_| None, &rst, &Config::default()).unwrap();
        let out: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(CLASS)).unwrap();
        let raw: Vec<u8> = rf.zs.decompress(&out.z).unwrap();
        let es: Vec<Entry> = crate::sarc::parse(&raw).unwrap();

        assert!(es.iter().any(|e| e.name == pk::actor_file(CLASS)));
        assert!(es.iter().any(|e| e.name == kit::ridable_file(CLASS)));

        let cs: &Entry = es.iter().find(|e| e.name == kit::cs_file(CLASS)).unwrap();
        let csy: Byml = Byml::parse(&cs.data).unwrap();
        assert!(csy.root.get("LookIKControllerNamePathAry").is_none());
        assert!(csy.root.get("HelperBoneControlBoneGroup").is_none());
        if let Node::Map(entries) = &csy.root {
            assert!(!entries.iter().any(|(k, _)| k.starts_with("Cloth")));
        }

        let mi: &Entry = es.iter().find(|e| e.name == kit::model_file(CLASS)).unwrap();
        let miy: Byml = Byml::parse(&mi.data).unwrap();
        assert_eq!(miy.root.get("ModelProjectName").and_then(Node::as_str), Some("Npc_Hylia_WN_008"));
        assert_eq!(miy.root.get("FmdbName").and_then(Node::as_str), Some("Npc_Hylia_WN_008"));

        let ap: &Entry = es.iter().find(|e| e.name == kit::anim_file(CLASS)).unwrap();
        let apy: Byml = Byml::parse(&ap.data).unwrap();
        let res: &[Node] = apy.root.get("AnimationResources").and_then(Node::as_arr).unwrap();
        let rd: &Node = res.iter().find(|n| n.get("ModelProjectName").and_then(Node::as_str) == Some("Enemy_ReDead_Animation")).unwrap();
        assert_eq!(rd.get("IsRetarget"), Some(&Node::Bool(true)));
        assert_eq!(rd.get("RetargetModel").and_then(Node::as_str), Some("Skeleton"));

        let rb: &Entry = es.iter().find(|e| e.name == kit::ridable_file(CLASS)).unwrap();
        let rby: Byml = Byml::parse(&rb.data).unwrap();
        let rb_str: String = format!("{:?}", rby.root);
        assert!(rb_str.contains("Root"));
        assert!(!rb_str.contains("PlayerRide"));

        let ai_out: &Out = m.outs.iter().find(|o| o.path == ACTOR_INFO).unwrap();
        let ai_raw: Vec<u8> = rf.zs.decompress(&ai_out.z).unwrap();
        let aiy: Byml = Byml::parse(&ai_raw).unwrap();
        let row: &Node = rows::need(&aiy, CLASS, ACTOR_INFO).unwrap();
        assert_eq!(row.get("ModelProjectName").and_then(Node::as_str), Some("Npc_Hylia_WN_008"));
        assert_eq!(row.get("FmdbName").and_then(Node::as_str), Some("Npc_Hylia_WN_008"));
    }

    #[test]
    fn feat_bombchu_gibdo_config_roundtrips_json_and_rejects_invalid_values() {
        let def: Config = Config::default();
        let text: String = def.to_json().pretty();
        let back: Config = Config::from_json(&crate::json::parse(&text).unwrap()).unwrap();
        assert_eq!(back, def);

        let partial: Config = Config::from_json(&crate::json::parse(r#"{"ridable_bone": "Spine_1"}"#).unwrap()).unwrap();
        assert_eq!(partial.ridable_bone, "Spine_1");
        assert_eq!(partial.donor_project, def.donor_project);

        assert!(Config::from_json(&crate::json::parse(r#"{"ridable_bone": ""}"#).unwrap()).is_err());
        assert!(Config::from_json(&crate::json::parse(r#"{"donor_project": "../bad"}"#).unwrap()).is_err());
        assert!(Config::from_json(&crate::json::parse(r#"{"unknown": "x"}"#).unwrap()).is_err());
    }
}
