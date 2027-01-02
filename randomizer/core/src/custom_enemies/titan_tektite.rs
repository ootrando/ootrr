use std::path::Path as P;

use crate::custom_enemies::pack as pk;
use crate::error::{Error as E, Res};
use crate::fight::apply as fa;
use crate::fight::recipe::{parse, Change, Layers, Recipe};
use crate::json::Json;
use crate::modpack::Pack;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::sarc::Entry;
use crate::staging::Out;

pub const BASE: &str = "Enemy_Tektite_Red";
pub const CLASS: &str = "Enemy_C_TitanTektite";
pub const UTILITY_SRC: &str = "AI/Enemy_Tektite_Red.utility.root.ainb";
pub const UTILITY_DST: &str = "AI/Enemy_C_TitanTektite.utility.root.ainb";
pub const DISCOVER_SRC: &str = "AI/Enemy_Tektite_Red_Discover.actionseq.root.ainb";
pub const DISCOVER_DST: &str = "AI/Enemy_C_TitanTektite_Discover.actionseq.root.ainb";
pub const ACTION_ROOT_SRC: &str = "AI/Enemy_Tektite_Red.action.root.ainb";
pub const ACTION_ROOT_DST: &str = "AI/Enemy_C_TitanTektite.action.root.ainb";
pub const JUMP_SRC: &str = "AI/Enemy_Tektite.action.Jump.module.ainb";
pub const JUMP_DST: &str = "AI/Enemy_TektiteC_TitanTektite.action.Jump.module.ainb";
pub const JUMP_ATK_SRC: &str = "AI/Enemy_Tektite.action.JumpAttack.module.ainb";
pub const JUMP_ATK_DST: &str = "AI/Enemy_TektiteC_TitanTektite.action.JumpAttack.module.ainb";
pub const ACTION_ASC_SRC: &str = "Game/BSA/ActionSeqContainer/Enemy_Tektite_Red.game__bsa__ActionSeqContainer.bgyml";
pub const ACTION_ASC_DST: &str = "Game/BSA/ActionSeqContainer/Enemy_C_TitanTektite.game__bsa__ActionSeqContainer.bgyml";
pub const SCHED_SRC: &str = "BSA/SchedulerParam/Enemy_Tektite_Red.game__bsa__SchedulerParam.bgyml";
pub const SCHED_DST: &str = "BSA/SchedulerParam/Enemy_C_TitanTektite.game__bsa__SchedulerParam.bgyml";

const RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_TitanTektite.json");

const MAX_HP: i32 = 50;
const SPAWN_HP_DELTA: i32 = -40;
const GROW_HEAL: i32 = 10;
const TIERS: [i32; 4] = [10, 20, 30, 40];
const SCALES: [f32; 5] = [0.7, 1.2, 2.0, 3.2, 4.5];
const JUMP_VALS: [f32; 5] = [2.4, 2.9, 3.8, 4.6, 5.5];
const DMG_RATES: [f32; 5] = [1.0, 1.0, 1.5, 1.5, 2.0];
const TRACK_RANGE: f32 = 45.0;
const BULGE_HALF_FRAMES: f32 = 24.0;
const GROW_COOLDOWN_FRAMES: f32 = 180.0;
const GROW_WINDUP_FRAMES: f32 = 30.0;
const GROW_TRUE_PROB: f32 = 0.65;
const GROW_FALSE_PROB: f32 = 0.35;

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub max_hp: i32,
    pub spawn_hp_delta: i32,
    pub grow_heal: i32,
    pub tiers: [i32; 4],
    pub scales: [f32; 5],
    pub jump_vals: [f32; 5],
    pub dmg_rates: [f32; 5],
    pub track_range: f32,
    pub bulge_half_frames: f32,
    pub grow_cooldown_frames: f32,
    pub grow_windup_frames: f32,
    pub grow_true_prob: f32,
    pub grow_false_prob: f32,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            max_hp: MAX_HP,
            spawn_hp_delta: SPAWN_HP_DELTA,
            grow_heal: GROW_HEAL,
            tiers: TIERS,
            scales: SCALES,
            jump_vals: JUMP_VALS,
            dmg_rates: DMG_RATES,
            track_range: TRACK_RANGE,
            bulge_half_frames: BULGE_HALF_FRAMES,
            grow_cooldown_frames: GROW_COOLDOWN_FRAMES,
            grow_windup_frames: GROW_WINDUP_FRAMES,
            grow_true_prob: GROW_TRUE_PROB,
            grow_false_prob: GROW_FALSE_PROB,
        }
    }
}

fn j_i32(v: &Json, k: &str) -> Res<i32> {
    let n: i64 = v.as_i64().ok_or_else(|| E::Msg(format!("titan tektite config: {k} must be an integer")))?;
    i32::try_from(n).map_err(|_| E::Msg(format!("titan tektite config: {k} out of i32 range")))
}

fn j_f32(v: &Json, k: &str) -> Res<f32> {
    let n: f64 = v.as_f64().ok_or_else(|| E::Msg(format!("titan tektite config: {k} must be a number")))?;
    if !n.is_finite() {
        return Err(E::Msg(format!("titan tektite config: {k} must be finite")));
    }
    Ok(n as f32)
}

fn j_i32_arr<const N: usize>(v: &Json, k: &str) -> Res<[i32; N]> {
    let a: &[Json] = v.as_arr().ok_or_else(|| E::Msg(format!("titan tektite config: {k} must be an array")))?;
    if a.len() != N {
        return Err(E::Msg(format!("titan tektite config: {k} must have {N} items, got {}", a.len())));
    }
    let mut out: [i32; N] = [0; N];
    for (i, item) in a.iter().enumerate() {
        out[i] = j_i32(item, k)?;
    }
    Ok(out)
}

fn j_f32_arr<const N: usize>(v: &Json, k: &str) -> Res<[f32; N]> {
    let a: &[Json] = v.as_arr().ok_or_else(|| E::Msg(format!("titan tektite config: {k} must be an array")))?;
    if a.len() != N {
        return Err(E::Msg(format!("titan tektite config: {k} must have {N} items, got {}", a.len())));
    }
    let mut out: [f32; N] = [0.0; N];
    for (i, item) in a.iter().enumerate() {
        out[i] = j_f32(item, k)?;
    }
    Ok(out)
}

impl Config {
    pub fn validate(&self) -> Res<()> {
        if self.max_hp <= 0 {
            return Err(E::Msg("titan tektite config: max_hp must be positive".to_string()));
        }
        if self.grow_heal <= 0 {
            return Err(E::Msg("titan tektite config: grow_heal must be positive".to_string()));
        }
        for w in self.tiers.windows(2) {
            if w[0] >= w[1] {
                return Err(E::Msg("titan tektite config: tiers must be strictly increasing".to_string()));
            }
        }
        if self.tiers[0] <= 0 || self.tiers[3] >= self.max_hp {
            return Err(E::Msg("titan tektite config: tiers must lie within 1..max_hp".to_string()));
        }
        for (name, vals) in [("scales", &self.scales), ("jump_vals", &self.jump_vals), ("dmg_rates", &self.dmg_rates)] {
            if vals.iter().any(|x| !x.is_finite() || *x <= 0.0) {
                return Err(E::Msg(format!("titan tektite config: {name} must contain positive finite numbers")));
            }
        }
        for (name, val) in [
            ("track_range", self.track_range),
            ("bulge_half_frames", self.bulge_half_frames),
            ("grow_cooldown_frames", self.grow_cooldown_frames),
            ("grow_windup_frames", self.grow_windup_frames),
        ] {
            if !val.is_finite() || val <= 0.0 {
                return Err(E::Msg(format!("titan tektite config: {name} must be positive and finite")));
            }
        }
        if !self.grow_true_prob.is_finite()
            || !self.grow_false_prob.is_finite()
            || self.grow_true_prob < 0.0
            || self.grow_false_prob < 0.0
            || self.grow_true_prob + self.grow_false_prob <= 0.0
        {
            return Err(E::Msg("titan tektite config: grow probabilities must be non-negative with positive sum".to_string()));
        }
        Ok(())
    }

    pub fn to_json(&self) -> Json {
        let f_arr = |xs: &[f32]| Json::Arr(xs.iter().map(|&x| Json::Num(x as f64)).collect());
        let i_arr = |xs: &[i32]| Json::Arr(xs.iter().map(|&x| Json::from(x as i64)).collect());
        Json::obj()
            .with("max_hp", (self.max_hp as i64).into())
            .with("spawn_hp_delta", (self.spawn_hp_delta as i64).into())
            .with("grow_heal", (self.grow_heal as i64).into())
            .with("tiers", i_arr(&self.tiers))
            .with("scales", f_arr(&self.scales))
            .with("jump_vals", f_arr(&self.jump_vals))
            .with("dmg_rates", f_arr(&self.dmg_rates))
            .with("track_range", Json::Num(self.track_range as f64))
            .with("bulge_half_frames", Json::Num(self.bulge_half_frames as f64))
            .with("grow_cooldown_frames", Json::Num(self.grow_cooldown_frames as f64))
            .with("grow_windup_frames", Json::Num(self.grow_windup_frames as f64))
            .with("grow_true_prob", Json::Num(self.grow_true_prob as f64))
            .with("grow_false_prob", Json::Num(self.grow_false_prob as f64))
    }

    pub fn from_json(j: &Json) -> Res<Config> {
        let entries: &[(String, Json)] = j.as_obj().ok_or_else(|| E::Msg("titan tektite config: root must be a JSON object".to_string()))?;
        let mut cfg: Config = Config::default();
        for (k, v) in entries {
            match k.as_str() {
                "max_hp" => cfg.max_hp = j_i32(v, k)?,
                "spawn_hp_delta" => cfg.spawn_hp_delta = j_i32(v, k)?,
                "grow_heal" => cfg.grow_heal = j_i32(v, k)?,
                "tiers" => cfg.tiers = j_i32_arr(v, k)?,
                "scales" => cfg.scales = j_f32_arr(v, k)?,
                "jump_vals" => cfg.jump_vals = j_f32_arr(v, k)?,
                "dmg_rates" => cfg.dmg_rates = j_f32_arr(v, k)?,
                "track_range" => cfg.track_range = j_f32(v, k)?,
                "bulge_half_frames" => cfg.bulge_half_frames = j_f32(v, k)?,
                "grow_cooldown_frames" => cfg.grow_cooldown_frames = j_f32(v, k)?,
                "grow_windup_frames" => cfg.grow_windup_frames = j_f32(v, k)?,
                "grow_true_prob" => cfg.grow_true_prob = j_f32(v, k)?,
                "grow_false_prob" => cfg.grow_false_prob = j_f32(v, k)?,
                other => return Err(E::Msg(format!("titan tektite config: unknown field '{other}'"))),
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
    let mut r: Recipe = parse(RECIPE).map_err(|e| E::Msg(format!("titan tektite recipe: {e}")))?;
    for ch in &mut r.changes {
        match ch {
            Change::Data { file, path, to, .. } if file == "LifeParameters" && path == "MaxLife" => {
                *to = Some(Json::Int(i64::from(cfg.max_hp)));
            }
            Change::Data { file, path, to, .. } if file == "PerceptionReceiverParam" && path == "SightParam/TrackHorizontalRange" => {
                *to = Some(Json::Num(f64::from(cfg.track_range)));
            }
            Change::Behavior { card, values, .. } if card == "hp_tier_growth" => {
                set_val(values, "spawn_hp_delta", Json::Int(i64::from(cfg.spawn_hp_delta)));
                set_val(values, "grow_heal", Json::Int(i64::from(cfg.grow_heal)));
                for (i, &t) in cfg.tiers.iter().enumerate() {
                    set_val(values, &format!("tier_{}", i + 1), Json::Int(i64::from(t)));
                }
                for (i, &s) in cfg.scales.iter().enumerate() {
                    set_val(values, &format!("scale_{}", i + 1), Json::Num(f64::from(s)));
                }
                for (i, &d) in cfg.dmg_rates.iter().enumerate() {
                    set_val(values, &format!("dmg_rate_{}", i + 1), Json::Num(f64::from(d)));
                }
                set_val(values, "bulge_half_frames", Json::Num(f64::from(cfg.bulge_half_frames)));
                set_val(values, "grow_cooldown_frames", Json::Num(f64::from(cfg.grow_cooldown_frames)));
                set_val(values, "grow_windup_frames", Json::Num(f64::from(cfg.grow_windup_frames)));
                set_val(values, "grow_true_prob", Json::Num(f64::from(cfg.grow_true_prob)));
                set_val(values, "grow_false_prob", Json::Num(f64::from(cfg.grow_false_prob)));
            }
            Change::Behavior { card, values, .. } if card == "discover_intro_heal" => {
                set_val(values, "hp_threshold", Json::Int(i64::from(cfg.tiers[0])));
                set_val(values, "heal_amount", Json::Int(i64::from(cfg.grow_heal)));
            }
            Change::Behavior { card, values, .. } if card == "hp_tier_jump_scaling" => {
                for (i, &t) in cfg.tiers.iter().enumerate() {
                    set_val(values, &format!("tier_{}", i + 1), Json::Int(i64::from(t)));
                }
                for (i, &j) in cfg.jump_vals.iter().enumerate() {
                    set_val(values, &format!("jump_{}", i + 1), Json::Num(f64::from(j)));
                }
            }
            _ => {}
        }
    }
    Ok(r)
}

pub fn build_with(base: &[Entry], from: &str, class: &str, cfg: &Config) -> Res<Vec<Entry>> {
    let mut r: Recipe = recipe_for(cfg)?;
    r.base = from.to_string();
    r.enemy = class.to_string();
    let mut rf: Romfs = Romfs::bare(P::new("."));
    let ap: fa::Applied = fa::apply(base, &r, &mut rf).map_err(|f| E::Msg(f.to_string()))?;
    Ok(ap.entries)
}

pub fn build(base: &[Entry], from: &str, class: &str) -> Res<Vec<Entry>> {
    build_with(base, from, class, &Config::default())
}

pub fn stage_with(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, classes: &[&str], layers: &Layers) -> Res<pk::Made> {
    if !classes.contains(&CLASS) {
        return Ok(pk::Made::default());
    }
    let r: Recipe = parse(RECIPE).map_err(|e| E::Msg(format!("titan tektite recipe: {e}")))?;
    let r: Recipe = layers.resolve(&r).map_err(|e| E::Msg(e.to_string()))?;
    let (m, _notes): (pk::Made, Vec<fa::Note>) = fa::stage_layers(rf, have, rst, &r, layers).map_err(|f| E::Msg(f.to_string()))?;
    Ok(m)
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, classes: &[&str]) -> Res<pk::Made> {
    stage_with(rf, have, rst, classes, &Layers::default())
}

pub fn write(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>, classes: &[&str], layers: &Layers) -> Res<(usize, Vec<fa::StageRecord>)> {
    if !classes.contains(&CLASS) {
        return Ok((0, Vec::new()));
    }
    pk::write_staged_records(rf, pk, rst, "titan tektite: no size table", |rf, have, t| stage_with(rf, have, t, classes, layers))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::show::show;
    use crate::ainb::{audit, Ainb};
    use crate::byml::{Byml, Node};
    use std::path::PathBuf as PB;

    #[test]
    fn titan_tektite_is_hand_only_and_excluded_from_random_pool() {
        let d: &crate::enemy_rando::data::Data = crate::enemy_rando::data::data().unwrap();
        assert!(!d.can_be_randomly_placed(CLASS));
        assert!(d.can_be_hand_placed(CLASS));
        assert!(!d.placeable().iter().any(|k| k.id == CLASS));
        assert!(!crate::enemy_rando::plan::eligible_kinds(d, None).iter().any(|k| k.id == CLASS));
    }

    #[test]
    fn titan_tektite_stages_and_audits_cleanly() {
        let Some(dir) = ootrr_game::test_romfs::env_os().map(PB::from) else { return };
        if !dir.is_dir() {
            return;
        }
        let mut rf: Romfs = Romfs::open(&dir).unwrap();
        let rst: Rst = crate::rsizetable::load(&mut rf).unwrap();
        let m: pk::Made = pk::stage_with(&mut rf, &|_| None, &rst, &[CLASS], base_of, build).unwrap();
        let out: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(CLASS)).unwrap();
        let raw: Vec<u8> = rf.zs.decompress(&out.z).unwrap();
        let es: Vec<Entry> = crate::sarc::parse(&raw).unwrap();

        for path in [UTILITY_DST, DISCOVER_DST, JUMP_DST, JUMP_ATK_DST, ACTION_ROOT_DST] {
            let e: &Entry = es.iter().find(|e| e.name == path).unwrap();
            let a: Ainb = Ainb::parse(&e.data).unwrap();
            assert!(audit(&a).is_empty(), "{path}: {:?}", audit(&a));
        }

        let u: Ainb = Ainb::parse(&es.iter().find(|e| e.name == UTILITY_DST).unwrap().data).unwrap();
        assert_eq!(u.find_els("QueryActorLife").len(), 1);
        assert_eq!(u.find_els("OneShotLifeSetOwnLife").len(), 2);
        assert_eq!(u.find_els("ExecuteSensorHitSetupAttack").len(), 5);
        assert_eq!(u.find_els("QueryGenericGetRandomBool").len(), 1);
        assert_eq!(u.find_els("QueryLifeIsExternalDamaged").len(), 1);
        let u_txt: String = show(&u);
        assert!(u_txt.contains("in s32 SetValue = -40"));
        assert!(u_txt.contains("in bool Input = false from 11.2"), "{u_txt}");

        let d_ain: Ainb = Ainb::parse(&es.iter().find(|e| e.name == DISCOVER_DST).unwrap().data).unwrap();
        assert_eq!(d_ain.find_els("OneShotLifeSetOwnLife").len(), 1);

        let lp: Byml = Byml::parse(&es.iter().find(|e| e.name == format!("Life/LifeParameters/{CLASS}.game__life__LifeParameters.bgyml")).unwrap().data).unwrap();
        assert_eq!(lp.root.get("MaxLife"), Some(&Node::I32(MAX_HP)));

        let perc: Byml = Byml::parse(&es.iter().find(|e| e.name == format!("Component/PerceptionReceiverParam/{CLASS}.game__component__PerceptionReceiverParam.bgyml")).unwrap().data).unwrap();
        assert_eq!(perc.root.get("SightParam").and_then(|s| s.get("TrackHorizontalRange")), Some(&Node::F32(TRACK_RANGE)));

        let base_raw: Vec<u8> = rf.read_zs(&pk::pack_of(BASE)).unwrap();
        let base_es: Vec<Entry> = crate::sarc::parse(&base_raw).unwrap();
        let def_es: Vec<Entry> = build_with(&base_es, BASE, CLASS, &Config::default()).unwrap();
        let ship_es: Vec<Entry> = build(&base_es, BASE, CLASS).unwrap();
        assert_eq!(crate::sarc::write(&def_es).unwrap(), crate::sarc::write(&ship_es).unwrap());
    }

    #[test]
    fn feat_titan_tektite_config_roundtrips_json_and_rejects_invalid_values() {
        let def: Config = Config::default();
        let text: String = def.to_json().pretty();
        let back: Config = Config::from_json(&crate::json::parse(&text).unwrap()).unwrap();
        assert_eq!(back, def);

        let partial: Config = Config::from_json(&crate::json::parse(r#"{"track_range": 60.0}"#).unwrap()).unwrap();
        assert_eq!(partial.track_range, 60.0);
        assert_eq!(partial.max_hp, def.max_hp);

        assert!(Config::from_json(&crate::json::parse(r#"{"tiers": [20, 10, 30, 40]}"#).unwrap()).is_err());
        assert!(Config::from_json(&crate::json::parse(r#"{"bulge_half_frames": 0.0}"#).unwrap()).is_err());
        assert!(Config::from_json(&crate::json::parse(r#"{"scales": [1.0, 2.0]}"#).unwrap()).is_err());
        assert!(Config::from_json(&crate::json::parse(r#"{"unknown_key": 1}"#).unwrap()).is_err());
    }
}
