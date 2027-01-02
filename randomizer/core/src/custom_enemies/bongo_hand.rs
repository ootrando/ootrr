use crate::custom_enemies::pack as pk;
use crate::error::{Error as E, Res};
use crate::fight::apply as fa;
use crate::fight::recipe::{parse, Change, Layers, Recipe};
use crate::json::Json;
use crate::modpack::Pack;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::staging::Out;

pub const BASE: &str = "Enemy_DungeonBoss_BongoBongo_RightHand";
pub const PERC_BASE: &str = "Enemy_DungeonBoss_BongoBongo";
pub const CLASS: &str = "Enemy_C_BongoHand";
pub const BRAIN_SRC: &str = "AI/Enemy_DungeonBoss_BongoBongo_RightHand.brain.root.ainb";
pub const BRAIN_DST: &str = "AI/Enemy_C_BongoHand.brain.root.ainb";
pub const ACTION_DST: &str = "AI/Enemy_C_BongoHand.action.root.ainb";
pub const UTILITY_SRC: &str = "AI/Enemy_DungeonBoss_BongoBongo_RightHand.utility.root.ainb";
pub const UTILITY_DST: &str = "AI/Enemy_C_BongoHand.utility.root.ainb";
pub const DEATH_COMMON: &str = "?Component/DeathParam/EnemyCommon.game__component__DeathParam.bgyml";
pub const LOGIC_SIMPLE: &str = "Work/Logic/NodeDefinition/Node/ActorLogicSimpleActor.aidefn";
pub const NO_RESPAWN: &str = "?Component/ActorGameDataSetting/BancResetNoItemWarp.game__component__ActorGameDataSetting.bgyml";
pub const CUE_APPEAR: [&str; 2] = ["PunchWind", "Hand_Trail"];
pub const CUE_STRIKE: &str = "ChopAttack";
pub const CUE_VANISH: &str = "ShockWave_R";
pub const MAX_LIFE: i32 = 1;
pub const SWEEP_LEFT: i32 = 4;
pub const SWEEP_RIGHT: i32 = 5;
pub const SWEEP_TYPE: i32 = 3;
pub const SWEEP_DAMAGE_RATE: f32 = 1.0;

const RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_BongoHand.json");

const GUARD_DISTANCE_M: f32 = 7.5;
const HAND_SCALE: f32 = 0.3;
const WINDUP_FRAMES: f32 = 35.0;
const SWEEP_HALF_FRAMES: f32 = 35.0;
const SWEEP_SPEED_MPS: f32 = 7.0;
const FOLLOW_FRAMES: f32 = 25.0;
const COOLDOWN_FRAMES: f32 = 90.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub guard_distance_m: f32,
    pub hand_scale: f32,
    pub windup_frames: f32,
    pub sweep_half_frames: f32,
    pub sweep_speed_mps: f32,
    pub follow_frames: f32,
    pub cooldown_frames: f32,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            guard_distance_m: GUARD_DISTANCE_M,
            hand_scale: HAND_SCALE,
            windup_frames: WINDUP_FRAMES,
            sweep_half_frames: SWEEP_HALF_FRAMES,
            sweep_speed_mps: SWEEP_SPEED_MPS,
            follow_frames: FOLLOW_FRAMES,
            cooldown_frames: COOLDOWN_FRAMES,
        }
    }
}

fn j_f32(v: &Json, k: &str) -> Res<f32> {
    let n: f64 = v.as_f64().ok_or_else(|| E::Msg(format!("bongo hand config: {k} must be a number")))?;
    if !n.is_finite() {
        return Err(E::Msg(format!("bongo hand config: {k} must be finite")));
    }
    Ok(n as f32)
}

impl Config {
    pub fn validate(&self) -> Res<()> {
        for (name, val) in [("guard_distance_m", self.guard_distance_m), ("hand_scale", self.hand_scale), ("sweep_speed_mps", self.sweep_speed_mps)] {
            if !val.is_finite() || val <= 0.0 {
                return Err(E::Msg(format!("bongo hand config: {name} must be positive and finite")));
            }
        }
        for (name, val) in [
            ("windup_frames", self.windup_frames),
            ("sweep_half_frames", self.sweep_half_frames),
            ("follow_frames", self.follow_frames),
            ("cooldown_frames", self.cooldown_frames),
        ] {
            if !val.is_finite() || val < 1.0 {
                return Err(E::Msg(format!("bongo hand config: {name} must be at least 1 frame")));
            }
        }
        Ok(())
    }

    pub fn to_json(&self) -> Json {
        Json::obj()
            .with("guard_distance_m", Json::Num(self.guard_distance_m as f64))
            .with("hand_scale", Json::Num(self.hand_scale as f64))
            .with("windup_frames", Json::Num(self.windup_frames as f64))
            .with("sweep_half_frames", Json::Num(self.sweep_half_frames as f64))
            .with("sweep_speed_mps", Json::Num(self.sweep_speed_mps as f64))
            .with("follow_frames", Json::Num(self.follow_frames as f64))
            .with("cooldown_frames", Json::Num(self.cooldown_frames as f64))
    }

    pub fn from_json(j: &Json) -> Res<Config> {
        let entries: &[(String, Json)] = j.as_obj().ok_or_else(|| E::Msg("bongo hand config: root must be a JSON object".to_string()))?;
        let mut cfg: Config = Config::default();
        for (k, v) in entries {
            match k.as_str() {
                "guard_distance_m" => cfg.guard_distance_m = j_f32(v, k)?,
                "hand_scale" => cfg.hand_scale = j_f32(v, k)?,
                "windup_frames" => cfg.windup_frames = j_f32(v, k)?,
                "sweep_half_frames" => cfg.sweep_half_frames = j_f32(v, k)?,
                "sweep_speed_mps" => cfg.sweep_speed_mps = j_f32(v, k)?,
                "follow_frames" => cfg.follow_frames = j_f32(v, k)?,
                "cooldown_frames" => cfg.cooldown_frames = j_f32(v, k)?,
                other => return Err(E::Msg(format!("bongo hand config: unknown field '{other}'"))),
            }
        }
        cfg.validate()?;
        Ok(cfg)
    }
}

pub fn base_of(g: &str) -> Option<&'static str> {
    (g == CLASS).then_some(BASE)
}

pub fn sources() -> Vec<String> {
    vec![pk::pack_of(BASE)]
}

pub fn placed(rf: &mut Romfs, outs: &[Out]) -> Res<Vec<&'static str>> {
    pk::placed_of(rf, outs, &[CLASS])
}

pub fn cues() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = CUE_APPEAR.to_vec();
    v.push(CUE_STRIKE);
    v.push(CUE_VANISH);
    v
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
    let mut r: Recipe = parse(RECIPE).map_err(|e| E::Msg(format!("bongo hand recipe: {e}")))?;
    for ch in &mut r.changes {
        if let Change::Behavior { card, values, .. } = ch
            && card == "phantom_hand_ambush"
        {
            set_val(values, "guard_distance_m", Json::Num(f64::from(cfg.guard_distance_m)));
            set_val(values, "hand_scale", Json::Num(f64::from(cfg.hand_scale)));
            set_val(values, "windup_frames", Json::Num(f64::from(cfg.windup_frames)));
            set_val(values, "sweep_half_frames", Json::Num(f64::from(cfg.sweep_half_frames)));
            set_val(values, "sweep_speed_mps", Json::Num(f64::from(cfg.sweep_speed_mps)));
            set_val(values, "follow_frames", Json::Num(f64::from(cfg.follow_frames)));
            set_val(values, "cooldown_frames", Json::Num(f64::from(cfg.cooldown_frames)));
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
    pk::write_staged_records(rf, pk, rst, "bongo hand: no size table", |rf, have, t| stage_with(rf, have, t, &Config::default(), layers))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::show::show;
    use crate::ainb::{audit, Ainb};
    use crate::byml::{Byml, Node};
    use crate::custom_enemies::kit;
    use crate::difficulty::elink::{self, Link};
    use crate::difficulty::fx::RUNTIME_NAME;
    use crate::sarc::{self, Entry};
    use std::path::PathBuf as PB;

    fn find<'a>(base: &'a [Entry], path: &str) -> Res<&'a Entry> {
        base.iter().find(|e| e.name == path).ok_or_else(|| E::Msg(format!("bongo hand: pack has no {path}")))
    }

    const HAND_SET: &str = "Effect/Enemy_DungeonBoss_BongoBongo_RightHand.Nin_Ounce_NVN2.vsetb.byml.zs";
    const STATIC_SET: &str = "Effect/static.Nin_Ounce_NVN2.vsetb.byml.zs";

    fn test_romfs() -> Option<Romfs> {
        let dir: PB = ootrr_game::test_romfs::env_os().map(PB::from)?;
        if dir.is_dir() { Some(Romfs::open(&dir).unwrap()) } else { None }
    }

    fn staged(rf: &mut Romfs) -> Vec<Entry> {
        let rst: Rst = crate::rsizetable::load(rf).unwrap();
        let m: pk::Made = stage(rf, &|_| None, &rst, &Config::default()).unwrap();
        let out: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(CLASS)).unwrap();
        let raw: Vec<u8> = rf.zs.decompress(&out.z).unwrap();
        sarc::parse(&raw).unwrap()
    }

    fn components(es: &[Entry]) -> Node {
        let ap: Byml = Byml::parse(&find(es, &pk::actor_file(CLASS)).unwrap().data).unwrap();
        ap.root.get("Components").unwrap().clone()
    }

    fn has_name(n: &Node, want: &str) -> bool {
        match n {
            Node::Map(pairs) => pairs.iter().any(|(k, v)| (k == "Name" && v.as_str() == Some(want)) || has_name(v, want)),
            Node::Arr(items) => items.iter().any(|x| has_name(x, want)),
            _ => false,
        }
    }

    #[test]
    fn bongo_hand_is_hand_only_and_excluded_from_random_pool() {
        let d: &crate::enemy_rando::data::Data = crate::enemy_rando::data::data().unwrap();
        assert!(!d.can_be_randomly_placed(CLASS));
        assert!(d.can_be_hand_placed(CLASS));
        assert!(!d.placeable().iter().any(|k| k.id == CLASS));
        assert!(!crate::enemy_rando::plan::eligible_kinds(d, None).iter().any(|k| k.id == CLASS));
        assert_eq!(crate::custom_enemies::base_of(CLASS), Some(BASE));
    }

    #[test]
    fn feat_bongo_hand_config_roundtrips_json_and_rejects_invalid_values() {
        let def: Config = Config::default();
        assert_eq!(def.hand_scale, 0.3);
        assert_eq!(def.guard_distance_m, 7.5);
        let text: String = def.to_json().pretty();
        let back: Config = Config::from_json(&crate::json::parse(&text).unwrap()).unwrap();
        assert_eq!(back, def);
        let partial: Config = Config::from_json(&crate::json::parse(r#"{"cooldown_frames": 120}"#).unwrap()).unwrap();
        assert_eq!(partial.cooldown_frames, 120.0);
        assert_eq!(partial.hand_scale, def.hand_scale);
        assert!(Config::from_json(&crate::json::parse(r#"{"hand_scale": 0.0}"#).unwrap()).is_err());
        assert!(Config::from_json(&crate::json::parse(r#"{"windup_frames": 0.5}"#).unwrap()).is_err());
        assert!(Config::from_json(&crate::json::parse(r#"{"guard_distance_m": "7"}"#).unwrap()).is_err());
        assert!(Config::from_json(&crate::json::parse(r#"{"unknown_key": 1}"#).unwrap()).is_err());
    }

    #[test]
    fn bongo_hand_stages_and_audits_cleanly() {
        let Some(mut rf) = test_romfs() else { return };
        let es: Vec<Entry> = staged(&mut rf);
        let u: Ainb = Ainb::parse(&find(&es, UTILITY_DST).unwrap().data).unwrap();
        assert!(audit(&u).is_empty(), "{:?}", audit(&u));
        let old_n: usize = Ainb::parse(&find(&es, UTILITY_SRC).unwrap().data).unwrap().els.len();
        let mine = |name: &str| -> Vec<usize> { u.find_els(name).into_iter().filter(|i| *i >= old_n).collect() };
        let root: usize = crate::ainb::root(&u).unwrap();
        assert!(root >= old_n, "the utility runs from the new root");
        let txt: String = show(&u);
        assert!(txt.contains("in f32 Scale = 0.3"), "{txt}");
        assert_eq!(mine("ExecuteActorChangeScale").len(), 1);
        assert_eq!(mine("ExecuteSensorHitSetupAttack").len(), 2);
        assert_eq!(mine("ExecutePhysicsCctSetForwardSpeedAndForwardSideVerticalSpeedRate").len(), 2);
        assert_eq!(mine("QueryGetPlayerStatusIsActiveGlassTruth").len(), 2);
        assert_eq!(mine("OneShotGameModelControllerSetVisible").len(), 4);
        assert_eq!(mine("OneShotXLinkSearchAndEmit").len(), cues().len());
        let cmds: Vec<&str> = mine("OneShotASPlay").into_iter().filter_map(|i| u.prop_str(i, "ASCommand")).collect();
        assert_eq!(cmds, ["Wait", "ChopSt", "Chop", "ChopEd", "Wait"]);
        let brain: Ainb = Ainb::parse(&find(&es, BRAIN_DST).unwrap().data).unwrap();
        assert!(audit(&brain).is_empty(), "{BRAIN_DST}");
        assert!(!brain.find_els("Common.MinimumPerceptionSetTarget.module").is_empty(), "{BRAIN_DST}");
        let action: Ainb = Ainb::parse(&find(&es, ACTION_DST).unwrap().data).unwrap();
        assert!(audit(&action).is_empty(), "{ACTION_DST}");
        assert!(show(&action).contains(" commands 1 "), "{ACTION_DST}");
        let a_root: usize = crate::ainb::root(&action).unwrap();
        assert_eq!(action.el_name(a_root), "ExecuteGenericDummyAction", "{ACTION_DST}");
        let bsa: Byml = Byml::parse(&find(&es, &format!("Component/BSAParam/{CLASS}.game__component__BSAParam.bgyml")).unwrap().data).unwrap();
        for (slot, dst) in [("BrainAinPath", BRAIN_DST), ("ActionSlotMainAin", ACTION_DST), ("UtilityAinPath", UTILITY_DST)] {
            assert_eq!(bsa.root.get(slot).and_then(Node::as_str), Some(kit::ain_work(dst).as_str()));
        }
    }

    #[test]
    fn bongo_hand_cues_are_in_the_hands_own_effect_set() {
        let Some(mut rf) = test_romfs() else { return };
        let es: Vec<Entry> = staged(&mut rf);
        let u: Ainb = Ainb::parse(&find(&es, UTILITY_DST).unwrap().data).unwrap();
        let emitted: Vec<&str> = u.find_els("OneShotXLinkSearchAndEmit").into_iter().filter_map(|i| u.in_str(i, "XLinkKeyName")).collect();
        assert_eq!(emitted, cues());
        let el: Byml = Byml::parse(&find(&es, "Component/ELink/Enemy_DungeonBoss_BongoBongo_RightHand.engine__component__ELinkParam.bgyml").unwrap().data).unwrap();
        assert_eq!(el.root.get("UserName").and_then(Node::as_str), Some(BASE));
        let l: Link = Link::parse(&rf.read_zs(elink::FILE).unwrap()).unwrap();
        let user: usize = l.user(BASE).unwrap();
        let hand: Vec<u8> = rf.read_zs(HAND_SET).unwrap();
        let resident: Vec<u8> = rf.read_zs(STATIC_SET).unwrap();
        let has = |d: &[u8], s: &str| -> bool { d.windows(s.len() + 1).any(|w| &w[..s.len()] == s.as_bytes() && w[s.len()] == 0) };
        for key in emitted {
            assert!(!key.starts_with("Dm_"), "{key} is a cutscene key");
            assert!(l.find_key(user, key).is_some(), "{key} is not a key of {BASE}");
            let effects: Vec<&str> = (0..l.users[user].calls.len())
                .filter(|c| l.key(user, *c) == Some(key))
                .filter_map(|c| l.param_at(l.users[user].calls[c].param_pos()))
                .filter_map(|p| p.get(RUNTIME_NAME).and_then(|v| l.text(v)))
                .collect();
            assert!(!effects.is_empty(), "{key} plays no effect");
            for fx in effects {
                assert!(has(&hand, fx) || has(&resident, fx), "{key} plays {fx}, which is in neither the hand's set nor the static set");
            }
        }
    }

    #[test]
    fn setup_attack_is_only_used_with_an_atk_sensor() {
        let Some(mut rf) = test_romfs() else { return };
        let es: Vec<Entry> = staged(&mut rf);
        let u: Ainb = Ainb::parse(&find(&es, UTILITY_DST).unwrap().data).unwrap();
        assert!(!u.find_els("ExecuteSensorHitSetupAttack").is_empty());
        let cs: Byml = Byml::parse(&find(&es, &kit::cs_file(BASE)).unwrap().data).unwrap();
        let sensors: &Node = cs.root.get("ControllerSensorNamePathAry").unwrap();
        assert!(has_name(sensors, "Atk"), "the controller set has no Atk sensor");
        assert!(components(&es).get("PhysicsRef").is_none(), "the clone keeps the hand's physics");
        let base_ap: Byml = Byml::parse(&find(&es, &pk::actor_file(BASE)).unwrap().data).unwrap();
        let phys: String = base_ap.root.get("Components").and_then(|c| c.get("PhysicsRef")).and_then(Node::as_str).unwrap().trim_start_matches('?').to_string();
        let py: Byml = Byml::parse(&find(&es, &phys).unwrap().data).unwrap();
        assert_eq!(py.root.get("ControllerSetPath").and_then(Node::as_str), Some(pk::work(&kit::cs_file(BASE)).as_str()));
    }

    #[test]
    fn bongo_hand_life_is_one_and_vulnerable() {
        let Some(mut rf) = test_romfs() else { return };
        let es: Vec<Entry> = staged(&mut rf);
        let c: Node = components(&es);
        let life_path: String = c.get("LifeRef").and_then(Node::as_str).unwrap().trim_start_matches('?').to_string();
        assert!(life_path.contains(CLASS));
        let life: Byml = Byml::parse(&find(&es, &life_path).unwrap().data).unwrap();
        assert!(life.root.get("InitInvincibilityType").is_none());
        let dp_work: String = life.root.get("DamageParameters").and_then(Node::as_str).unwrap().to_string();
        assert!(dp_work.contains(CLASS), "DamageParameters must point to clone: {dp_work}");
        let dp_bgyml: String = dp_work.trim_start_matches("Work/").replace(".gyml", ".bgyml");
        let dp_bytes: &[u8] = &find(&es, &dp_bgyml).unwrap().data;
        let enemy_hits: usize = dp_bytes.windows(4).filter(|w| *w == kit::ENEMY_DAMAGE_EXT.to_le_bytes()).count();
        let boss_hits: usize = dp_bytes.windows(4).filter(|w| *w == kit::BOSS_DAMAGE_EXT.to_le_bytes()).count();
        assert_eq!(enemy_hits, 1, "patched DamageParameters must carry ENEMY_DAMAGE_EXT once");
        assert_eq!(boss_hits, 0, "patched DamageParameters must not carry BOSS_DAMAGE_EXT");
        let params: String = life.root.get("LifeParameters").and_then(Node::as_str).unwrap().to_string();
        let params_bgyml: String = params.trim_start_matches("Work/").replace(".gyml", ".bgyml");
        let lp: Byml = Byml::parse(&find(&es, &params_bgyml).unwrap().data).unwrap();
        assert_eq!(lp.root.get("MaxLife"), Some(&Node::I32(MAX_LIFE)));
        let keese_raw: Vec<u8> = rf.read_zs(&pk::pack_of("Enemy_Keese")).unwrap();
        let keese: Vec<Entry> = sarc::parse(&keese_raw).unwrap();
        let shipped: Byml = Byml::parse(&find(&keese, kit::ONE_LIFE_FILE).unwrap().data).unwrap();
        assert_eq!(lp.root, shipped.root, "the shared one-life file must read the same as the one the game ships");
        assert_eq!(c.get("DeathRef").and_then(Node::as_str), Some(DEATH_COMMON));
        assert!(es.iter().any(|e| format!("?{}", e.name) == DEATH_COMMON));
        assert_eq!(c.get("ActorLogicNodeRef").and_then(Node::as_str), Some(LOGIC_SIMPLE));
        assert_eq!(c.get("ActorGameDataSetting").and_then(Node::as_str), Some(NO_RESPAWN));
    }
}
