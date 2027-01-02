use crate::ainb::{retitle, Ainb};
use crate::byml::{Byml, Node};
use crate::custom_enemies::floormaster_mini::{file as ai_file, files as ai_files, rename, repoint, stem as ai_stem};
use crate::custom_enemies::hookshot_shock::is_shape;
use crate::custom_enemies::pack::{self as pk, Made};
use crate::custom_enemies::readback as rb;
use crate::difficulty::size_data::SizeSpec;
use crate::difficulty::size_shapes::{self as sh, unwork, work};
use crate::error::{Error as E, Res};
use crate::flow_locations::dict_id;
use crate::pickup_pack::rows::{ACTOR_INFO, GAME_ACTOR_INFO};
use crate::pickup_pack::sizes::{file_size, pack_size};
use crate::pickup_pack::tag::{Table, TAG};
use crate::pickup_pack::PACK_DICT;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::sarc::{self, Entry};
use crate::staging::Out;
use crate::zs;

pub const SCRIPTED_LIFE: i32 = 100;
pub const MAX_LIFE: i32 = 99;
pub const MIN_INTERVAL: f64 = 5.0;
pub const MODEL_KEY: &str = "ModelInfoRef";
pub const PHYSICS_KEY: &str = "PhysicsRef";
pub const LIFE_KEY: &str = "LifeRef";
pub const TABLE_KEY: &str = "GameParameterTableRef";
pub const BALANCE_KEY: &str = "GameBalanceClientRef";
pub const SENSE_KEY: &str = "PerceptionReceiverRef";
pub const SLOPE_KEY: &str = "FittingModelToSlopeRef";
pub const BSA_KEY: &str = "BSARef";
pub const ATTACK_COMP: &str = "gamebalance_AttackParam";
pub const MOVE_COMP: &str = "MovementParam";
pub const DODONGO_COMP: &str = "DodongoParam";
pub const INTERVAL_KEY: &str = "AttackIntervalRef";
pub const SIGHT: &str = "SightParam";
pub const SIGHT_RANGES: &[&str] = &["AlertHorizontalRange", "DiscoverHorizontalRange", "TrackHorizontalRange"];
pub const DODONGO_FIRE_KEYS: &[&str] = &["FireMaxLength", "FireMaxWidth", "FireMinWidth", "FireAtkMaxYScale", "FireAttackRange", "FireWallCheckRadius"];
pub const SLOPE_RAY_KEYS: &[&str] = &["RayCastLength", "RayCastStartPosYOffset"];
const ATTENTION_KEY: &str = "ActorPositionCalculatorRef";
const ATTENTION_Y_KEYS: &[&str] = &["NaviPosYOffset", "NextAttentionPosYOffset", "CursorYOffset"];
const ACTION_MAIN_KEY: &str = "ActionSlotMainAin";
const SCHED_PARAM_KEY: &str = "SchedulerParamPath";
const AI_CONST_FLAG: u32 = 0x80_0000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlobalScale {
    pub hp: f32,
    pub damage: f32,
    pub speed: f32,
}

impl Default for GlobalScale {
    fn default() -> Self {
        GlobalScale { hp: 1.0, damage: 1.0, speed: 1.0 }
    }
}

pub fn life_of(base: i32, spec: &SizeSpec, g: GlobalScale) -> Option<i32> {
    if let Some(v) = spec.overrides.hp {
        return Some(v.clamp(1, i32::MAX as i64) as i32);
    }
    if !(1..SCRIPTED_LIFE).contains(&base) {
        return None;
    }
    let v: f64 = (base as f64 * spec.hp_mult * g.hp as f64).round();
    Some(v.clamp(1.0, MAX_LIFE as f64) as i32)
}

pub fn damage_of(base: i32, spec: &SizeSpec, g: GlobalScale) -> Option<i32> {
    if let Some(v) = spec.overrides.damage {
        return Some(v.clamp(1, i32::MAX as i64) as i32);
    }
    if base < 1 {
        return None;
    }
    let v: f64 = (base as f64 * spec.damage_mult * g.damage as f64).round();
    Some(v.clamp(1.0, i32::MAX as f64) as i32)
}

pub fn interval_of(v: f64, mult: f64) -> f64 {
    if v <= 0.0 {
        return v;
    }
    (v * mult).round().max(MIN_INTERVAL)
}

pub fn speed_of(key: &str, v: f64, spec: &SizeSpec, g: GlobalScale) -> Option<f64> {
    if !key.ends_with("Speed") {
        return None;
    }
    if key.contains("Rotate") {
        return Some(v * spec.turn_speed_mult);
    }
    Some(v * spec.speed_mult * g.speed as f64)
}

pub fn file_for(src: &str, class: &str) -> Res<String> {
    let (dir, name): (&str, &str) = src.rsplit_once('/').ok_or_else(|| E::Msg(format!("enemy sizes: {src} has no folder")))?;
    let ext: &str = name.split_once('.').ok_or_else(|| E::Msg(format!("enemy sizes: {src} has no extension")))?.1;
    Ok(format!("{dir}/{class}.{ext}"))
}

fn entry<'a>(es: &'a [Entry], p: &str) -> Res<&'a Entry> {
    es.iter().find(|e| e.name == p).ok_or_else(|| E::Msg(format!("enemy sizes: {p} is not in the pack, the game files differ")))
}

fn parse(e: &Entry) -> Res<Byml> {
    Byml::parse(&e.data).map_err(|x| E::Msg(format!("enemy sizes: {}: {x}", e.name)))
}

fn chain(es: &[Entry], p: &str) -> Res<Vec<Byml>> {
    let mut out: Vec<Byml> = vec![parse(entry(es, p)?)?];
    loop {
        let up: Option<String> = out.last().and_then(|y| y.root.get("$parent")).and_then(Node::as_str).and_then(unwork);
        let Some(up) = up else {
            return Ok(out);
        };
        if out.len() > sh::MAX_PARENTS {
            return Err(E::Msg(format!("enemy sizes: {p} has too many parents")));
        }
        let Some(e) = es.iter().find(|e| e.name == up) else {
            return Ok(out);
        };
        out.push(parse(e)?);
    }
}

fn find<'a>(ys: &'a [Byml], path: &[&str]) -> Option<&'a Node> {
    ys.iter().find_map(|y| path.iter().try_fold(&y.root, |n, k| n.get(k)))
}

fn keys(ys: &[Byml]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for y in ys {
        if let Node::Map(m) = &y.root {
            for (k, _) in m.iter().filter(|(k, _)| k != "$parent") {
                if !out.contains(k) {
                    out.push(k.clone());
                }
            }
        }
    }
    out
}

fn comp(es: &[Entry], file: &str, key: &str) -> Res<Option<String>> {
    let ys: Vec<Byml> = chain(es, file)?;
    Ok(find(&ys, &["Components", key]).and_then(Node::as_str).and_then(|s| s.strip_prefix('?')).map(|s| s.to_string()))
}

fn merged(ys: &[Byml], key: &str) -> Option<Node> {
    let mut out: Option<Node> = None;
    for y in ys.iter().rev() {
        let Some(Node::Map(m)) = y.root.get(key) else { continue };
        let o: &mut Node = out.get_or_insert_with(|| Node::Map(Vec::new()));
        for (k, v) in m {
            o.set(k, v.clone());
        }
    }
    out
}

fn num(n: &Node) -> Option<f64> {
    match n {
        Node::F32(v) => Some(*v as f64),
        Node::F64(v) => Some(*v),
        Node::I32(v) => Some(*v as f64),
        Node::U32(v) => Some(*v as f64),
        _ => None,
    }
}

fn like(n: &Node, v: f64) -> Node {
    match n {
        Node::F32(_) => Node::F32(v as f32),
        Node::F64(_) => Node::F64(v),
        Node::I32(_) => Node::I32(v.round() as i32),
        Node::U32(_) => Node::U32(v.round().max(0.0) as u32),
        other => other.clone(),
    }
}

struct Job<'a> {
    base: &'a [Entry],
    kind: &'a str,
    class: &'a str,
    spec: &'a SizeSpec,
    global: GlobalScale,
    actor: String,
    out: Vec<Entry>,
    comps: Vec<(&'static str, String)>,
}

impl Job<'_> {
    fn copy(&self, src: &str) -> Res<(String, Byml)> {
        Ok((file_for(src, self.class)?, parse(entry(self.base, src)?)?))
    }

    fn put(&mut self, name: String, y: &Byml) -> Res<()> {
        if self.out.iter().any(|e| e.name == name) {
            return Err(E::Msg(format!("enemy sizes: {name} would be written twice")));
        }
        self.out.push(Entry { name, data: y.write()? });
        Ok(())
    }

    fn model(&mut self) -> Res<()> {
        let src: String = comp(self.base, &self.actor, MODEL_KEY)?.ok_or_else(|| E::Msg(format!("enemy sizes: {} has no model file", self.kind)))?;
        let ys: Vec<Byml> = chain(self.base, &src)?;
        let (to, mut y): (String, Byml) = self.copy(&src)?;
        let old: Option<&Node> = find(&ys, &["DebugModelScale"]);
        let mut s: Node = Node::Map(Vec::new());
        for k in ["X", "Y", "Z"] {
            let v: f64 = old.and_then(|o| o.get(k)).and_then(num).unwrap_or(1.0);
            s.set(k, Node::F32((v * self.spec.scale) as f32));
        }
        y.root.set("DebugModelScale", s);
        if let Some(f) = self.spec.overrides.color_frame {
            let mut anims: Vec<Node> = find(&ys, &["ModelVariationAnims"]).and_then(Node::as_arr).map(|a| a.to_vec()).unwrap_or_default();
            let first: &mut Node = anims.first_mut().ok_or_else(|| E::Msg(format!("enemy sizes: {} has no colour animation for its colour override", self.kind)))?;
            first.set("Frame", Node::F32(f as f32));
            y.root.set("ModelVariationAnims", Node::Arr(anims));
        }
        self.put(to.clone(), &y)?;
        self.comps.push((MODEL_KEY, format!("?{to}")));
        Ok(())
    }

    fn has_dodongo_param(&self) -> Res<bool> {
        let Some(src) = comp(self.base, &self.actor, TABLE_KEY)? else {
            return Ok(false);
        };
        Ok(comp(self.base, &src, DODONGO_COMP)?.is_some())
    }

    fn physics(&mut self) -> Res<()> {
        let src: String = comp(self.base, &self.actor, PHYSICS_KEY)?.ok_or_else(|| E::Msg(format!("enemy sizes: {} has no physics file", self.kind)))?;
        let dodongo: bool = self.has_dodongo_param()?;
        let es: Vec<Entry> = sh::physics_entries_skip(self.base, self.kind, self.class, &src, self.spec.scale as f32, &|at| is_shape(at) || (dodongo && at.contains("_Atk_Bullet.")))?;
        for e in es {
            if self.out.iter().any(|o| o.name == e.name) {
                return Err(E::Msg(format!("enemy sizes: {} would be written twice", e.name)));
            }
            self.out.push(e);
        }
        self.comps.push((PHYSICS_KEY, format!("?{}", sh::physics_file(self.class))));
        Ok(())
    }

    fn life(&mut self) -> Res<()> {
        let Some(src) = comp(self.base, &self.actor, LIFE_KEY)? else {
            return Ok(());
        };
        let ys: Vec<Byml> = chain(self.base, &src)?;
        let Some(lp) = find(&ys, &["LifeParameters"]).and_then(Node::as_str).and_then(unwork) else {
            return Ok(());
        };
        let ls: Vec<Byml> = chain(self.base, &lp)?;
        let Some(Node::I32(max)) = find(&ls, &["MaxLife"]) else {
            return Ok(());
        };
        let Some(n) = life_of(*max, self.spec, self.global) else {
            return Ok(());
        };
        let (lto, mut ly): (String, Byml) = self.copy(&lp)?;
        ly.root.set("MaxLife", Node::I32(n));
        self.put(lto.clone(), &ly)?;
        let (cto, mut cy): (String, Byml) = self.copy(&src)?;
        cy.root.set("LifeParameters", Node::Str(work(&lto)));
        self.put(cto.clone(), &cy)?;
        self.comps.push((LIFE_KEY, format!("?{cto}")));
        Ok(())
    }

    fn attack(&mut self, src: &str) -> Res<Option<String>> {
        let ys: Vec<Byml> = chain(self.base, src)?;
        let Some(Node::I32(base)) = find(&ys, &["BaseAttackPower"]) else {
            return Ok(None);
        };
        let Some(n) = damage_of(*base, self.spec, self.global) else {
            return Ok(None);
        };
        let (to, mut y): (String, Byml) = self.copy(src)?;
        y.root.set("BaseAttackPower", Node::I32(n));
        self.put(to.clone(), &y)?;
        Ok(Some(to))
    }

    fn movement(&mut self, src: &str) -> Res<Option<String>> {
        let ys: Vec<Byml> = chain(self.base, src)?;
        let (to, mut y): (String, Byml) = self.copy(src)?;
        let mut hit: bool = false;
        for k in keys(&ys) {
            let Some(old) = find(&ys, &[&k]) else { continue };
            let Some(v) = num(old).and_then(|v| speed_of(&k, v, self.spec, self.global)) else { continue };
            y.root.set(&k, like(old, v));
            hit = true;
        }
        if !hit {
            return Ok(None);
        }
        self.put(to.clone(), &y)?;
        Ok(Some(to))
    }

    fn dodongo_param(&mut self, src: &str) -> Res<Option<String>> {
        let ys: Vec<Byml> = chain(self.base, src)?;
        let (to, mut y): (String, Byml) = self.copy(src)?;
        let mut hit: bool = false;
        for k in DODONGO_FIRE_KEYS {
            let Some(old) = find(&ys, &[k]) else { continue };
            let Some(v) = num(old) else { continue };
            y.root.set(k, like(old, v * self.spec.scale));
            hit = true;
        }
        if !hit {
            return Ok(None);
        }
        self.put(to.clone(), &y)?;
        Ok(Some(to))
    }

    fn table(&mut self) -> Res<()> {
        let Some(src) = comp(self.base, &self.actor, TABLE_KEY)? else {
            return Ok(());
        };
        let mut edits: Vec<(&'static str, String)> = Vec::new();
        if let Some(a) = comp(self.base, &src, ATTACK_COMP)? {
            if let Some(to) = self.attack(&a)? {
                edits.push((ATTACK_COMP, to));
            }
        }
        if let Some(m) = comp(self.base, &src, MOVE_COMP)? {
            if let Some(to) = self.movement(&m)? {
                edits.push((MOVE_COMP, to));
            }
        }
        if let Some(d) = comp(self.base, &src, DODONGO_COMP)? {
            if let Some(to) = self.dodongo_param(&d)? {
                edits.push((DODONGO_COMP, to));
            }
        }
        if edits.is_empty() {
            return Ok(());
        }
        let (to, mut y): (String, Byml) = self.copy(&src)?;
        if y.root.get("Components").is_none() {
            y.root.set("Components", Node::Map(Vec::new()));
        }
        let c: &mut Node = y.root.get_mut("Components").ok_or(E::Format("enemy sizes: a parameter table is not a map"))?;
        for (k, v) in edits {
            c.set(k, Node::Str(format!("?{v}")));
        }
        self.put(to.clone(), &y)?;
        self.comps.push((TABLE_KEY, format!("?{to}")));
        Ok(())
    }

    fn interval(&mut self) -> Res<()> {
        let Some(gbc) = comp(self.base, &self.actor, BALANCE_KEY)? else {
            return Ok(());
        };
        let gs: Vec<Byml> = chain(self.base, &gbc)?;
        let Some(iv) = find(&gs, &[INTERVAL_KEY]).and_then(Node::as_str).and_then(unwork) else {
            return Ok(());
        };
        let is: Vec<Byml> = chain(self.base, &iv)?;
        let (ito, mut iy): (String, Byml) = self.copy(&iv)?;
        for k in keys(&is).iter().filter(|k| k.contains("Interval")) {
            let Some(old) = find(&is, &[k]) else { continue };
            let Some(v) = num(old) else { continue };
            iy.root.set(k, like(old, interval_of(v, self.spec.attack_interval_mult)));
        }
        self.put(ito.clone(), &iy)?;
        let (gto, mut gy): (String, Byml) = self.copy(&gbc)?;
        gy.root.set(INTERVAL_KEY, Node::Str(work(&ito)));
        self.put(gto.clone(), &gy)?;
        self.comps.push((BALANCE_KEY, format!("?{gto}")));
        Ok(())
    }

    fn sense(&mut self) -> Res<()> {
        let Some(src) = comp(self.base, &self.actor, SENSE_KEY)? else {
            return Ok(());
        };
        let ys: Vec<Byml> = chain(self.base, &src)?;
        let (to, mut y): (String, Byml) = self.copy(&src)?;
        let mut hit: bool = false;
        if let Some(full) = merged(&ys, SIGHT) {
            y.root.set(SIGHT, full);
        }
        for k in SIGHT_RANGES {
            let Some(old) = find(&ys, &[SIGHT, k]) else { continue };
            let Some(v) = num(old).filter(|v| *v > 0.0) else { continue };
            let s: &mut Node = y.root.get_mut(SIGHT).ok_or(E::Format("enemy sizes: a sight block is not a map"))?;
            s.set(k, like(old, v * self.spec.sight_mult));
            hit = true;
        }
        if !hit {
            return Ok(());
        }
        self.put(to.clone(), &y)?;
        self.comps.push((SENSE_KEY, format!("?{to}")));
        Ok(())
    }

    fn lengths(&mut self, key: &'static str, names: &[&str], keep: fn(&f64) -> bool) -> Res<()> {
        let Some(src) = comp(self.base, &self.actor, key)? else {
            return Ok(());
        };
        let ys: Vec<Byml> = chain(self.base, &src)?;
        let (to, mut y): (String, Byml) = self.copy(&src)?;
        let mut hit: bool = false;
        for k in names {
            let Some(old) = find(&ys, &[k]) else { continue };
            let Some(v) = num(old).filter(keep) else { continue };
            y.root.set(k, like(old, v * self.spec.scale));
            hit = true;
        }
        if !hit {
            return Ok(());
        }
        self.put(to.clone(), &y)?;
        self.comps.push((key, format!("?{to}")));
        Ok(())
    }

    fn slope(&mut self) -> Res<()> {
        self.lengths(SLOPE_KEY, SLOPE_RAY_KEYS, |v| *v > 0.0)
    }

    fn attention(&mut self) -> Res<()> {
        self.lengths(ATTENTION_KEY, ATTENTION_Y_KEYS, |v| *v != 0.0)
    }

    fn dodongo_fire_ai(&mut self) -> Res<()> {
        if !self.has_dodongo_param()? {
            return Ok(());
        }
        let Some(bsa_src) = comp(self.base, &self.actor, BSA_KEY)? else {
            return Ok(());
        };
        let bsas: Vec<Byml> = chain(self.base, &bsa_src)?;
        let Some(main_work) = find(&bsas, &[ACTION_MAIN_KEY]).and_then(Node::as_str) else {
            return Ok(());
        };
        let Some(main_name) = main_work.rsplit('/').next().and_then(|s| s.strip_suffix(".ain")) else {
            return Ok(());
        };
        let main_ainb: String = format!("AI/{main_name}.ainb");
        if self.base.iter().all(|e| e.name != main_ainb) {
            return Err(E::Msg(format!("enemy sizes: {} has DodongoParam but missing {main_ainb}", self.kind)));
        }
        let mut main_g: Ainb = Ainb::parse(&entry(self.base, &main_ainb)?.data)?;
        let basic_file: String = ai_files(&main_g)
            .into_iter()
            .find(|f| f.ends_with(".action.basicattack.module.ainb"))
            .map(str::to_string)
            .ok_or_else(|| E::Msg(format!("enemy sizes: {} {main_ainb} references no .action.basicattack.module.ainb", self.kind)))?;
        let basic_ainb: String = format!("AI/{basic_file}");
        if self.base.iter().all(|e| e.name != basic_ainb) {
            return Err(E::Msg(format!("enemy sizes: {} missing {basic_ainb}", self.kind)));
        }
        let prefix: &str = main_work.rsplit_once('/').map(|(p, _)| p).unwrap_or("Work/AI/Root/Enemy");
        let new_basic: String = format!("AI/{}.action.basicattack.module.ainb", self.class);
        let new_main: String = format!("AI/{}.action.root.ainb", self.class);
        let new_main_work: String = format!("{prefix}/{}.action.root.ain", self.class);
        let mut basic: Ainb = Ainb::parse(&entry(self.base, &basic_ainb)?.data)?;
        let s: f32 = self.spec.scale as f32;
        scale_dodongo_basic(&mut basic, s)?;
        retitle(&mut basic, ai_stem(&new_basic));
        rb::sound(&basic, format_args!("enemy sizes dodongo basicattack: "), "; ")?;
        let old_basic_mod: &str = ai_stem(&basic_ainb);
        let hits: Vec<usize> = main_g.find_els(old_basic_mod);
        if hits.is_empty() {
            return Err(E::Msg(format!("enemy sizes: {} {main_ainb} has no element {old_basic_mod}", self.kind)));
        }
        for i in hits {
            rename(&mut main_g, i, ai_stem(&new_basic));
        }
        repoint(&mut main_g, ai_file(&basic_ainb), ai_file(&new_basic))?;
        retitle(&mut main_g, ai_stem(&new_main));
        rb::sound(&main_g, format_args!("enemy sizes dodongo action: "), "; ")?;
        self.out.push(Entry { name: new_basic, data: basic.write()? });
        self.out.push(Entry { name: new_main, data: main_g.write()? });
        let (bto, mut by): (String, Byml) = self.copy(&bsa_src)?;
        by.root.set(ACTION_MAIN_KEY, Node::Str(new_main_work));
        self.put(bto.clone(), &by)?;
        self.comps.push((BSA_KEY, format!("?{bto}")));
        Ok(())
    }

    fn skullfloortulla_ai(&mut self) -> Res<()> {
        if self.kind != crate::custom_enemies::skullwalltula::CLASS {
            return Ok(());
        }
        let Some(bsa_src) = comp(self.base, &self.actor, BSA_KEY)? else {
            return Ok(());
        };
        let bsas: Vec<Byml> = chain(self.base, &bsa_src)?;
        let Some(main_work) = find(&bsas, &[ACTION_MAIN_KEY]).and_then(Node::as_str) else {
            return Ok(());
        };
        let Some(main_name) = main_work.rsplit('/').next().and_then(|s| s.strip_suffix(".ain")) else {
            return Ok(());
        };
        let main_ainb: String = format!("AI/{main_name}.ainb");
        if self.base.iter().all(|e| e.name != main_ainb) {
            return Ok(());
        }
        let speed_scale: f32 = (self.spec.speed_mult * self.global.speed as f64) as f32;
        let interval_mult: f64 = self.spec.attack_interval_mult;

        let mut main_g: Ainb = Ainb::parse(&entry(self.base, &main_ainb)?.data)?;
        let main_refs: Vec<String> = ai_files(&main_g).into_iter().map(|s| s.to_string()).collect();
        let mut main_changed: bool = false;
        for (needle, tag) in [("BackHome", "BackHome"), ("Alert", "Alert")] {
            let Some(mod_file) = main_refs.iter().find(|f| f.contains(needle)) else {
                continue;
            };
            let mod_path: String = format!("AI/{mod_file}");
            if self.base.iter().all(|e| e.name != mod_path) {
                continue;
            }
            let new_mod: String = format!("AI/Skullwalltula{tag}_{}.module.ainb", self.class);
            let mut m: Ainb = Ainb::parse(&entry(self.base, &mod_path)?.data)?;
            for i in m.find_els("QueryApproachSpeed") {
                scale_f32_in(&mut m, i, "DesiredSpeed", speed_scale)?;
            }
            for i in m.find_els("QueryMathDivF32") {
                scale_f32_in(&mut m, i, "InputB", speed_scale)?;
            }
            retitle(&mut m, ai_stem(&new_mod));
            rb::sound(&m, format_args!("enemy sizes skullfloortulla {tag}: "), "; ")?;
            let old_stem: &str = ai_stem(&mod_path);
            for i in main_g.find_els(old_stem) {
                rename(&mut main_g, i, ai_stem(&new_mod));
            }
            repoint(&mut main_g, ai_file(&mod_path), ai_file(&new_mod))?;
            self.out.push(Entry { name: new_mod, data: m.write()? });
            main_changed = true;
        }

        let mut sched_new_work: Option<String> = None;
        if let Some(sched_work) = find(&bsas, &[SCHED_PARAM_KEY]).and_then(Node::as_str)
            && let Some(sched_src) = unwork(sched_work)
            && self.base.iter().any(|e| e.name == sched_src)
        {
            let (sched_to, mut sched_by): (String, Byml) = self.copy(&sched_src)?;
            let mut sched_changed: bool = false;
            if let Some(Node::Arr(verbs)) = sched_by.root.get_mut("BrainVerbs") {
                for v in verbs.iter_mut() {
                    let Some(asc_work) = v.get("ActionSeqContainer").and_then(Node::as_str).map(str::to_string) else {
                        continue;
                    };
                    let Some(asc_src) = unwork(&asc_work) else {
                        continue;
                    };
                    if self.base.iter().all(|e| e.name != asc_src) {
                        continue;
                    }
                    let (asc_to, mut asc_by): (String, Byml) = self.copy(&asc_src)?;
                    let mut asc_changed: bool = false;
                    if let Some(Node::Arr(seqs)) = asc_by.root.get_mut("ActionSeqs") {
                        for s in seqs.iter_mut() {
                            let Some(ain_work) = s.get("AinPath").and_then(Node::as_str).map(str::to_string) else {
                                continue;
                            };
                            if !ain_work.contains("LandBattle") {
                                continue;
                            }
                            let Some(lb_name) = ain_work.rsplit('/').next().and_then(|x| x.strip_suffix(".ain")) else {
                                continue;
                            };
                            let lb_path: String = format!("AI/{lb_name}.ainb");
                            if self.base.iter().all(|e| e.name != lb_path) {
                                continue;
                            }
                            let lb_prefix: &str = ain_work.rsplit_once('/').map(|(p, _)| p).unwrap_or("Work/AI/Root/Enemy");
                            let new_lb: String = format!("AI/Enemy_Skullwalltula_LandBattle_{}.actionseq.root.ainb", self.class);
                            let new_lb_work: String = format!("{lb_prefix}/Enemy_Skullwalltula_LandBattle_{}.actionseq.root.ain", self.class);
                            let mut lb: Ainb = Ainb::parse(&entry(self.base, &lb_path)?.data)?;
                            for i in lb.find_els("SelectorGenericFrameCounter") {
                                if let Some(old) = lb.prop_f32(i, "CountFrames") {
                                    let next: f32 = interval_of(old as f64, interval_mult) as f32;
                                    lb.set_prop_f32(i, "CountFrames", next)?;
                                }
                            }
                            retitle(&mut lb, ai_stem(&new_lb));
                            rb::sound(&lb, format_args!("enemy sizes skullfloortulla landbattle: "), "; ")?;
                            self.out.push(Entry { name: new_lb, data: lb.write()? });
                            s.set("AinPath", Node::Str(new_lb_work));
                            asc_changed = true;
                        }
                    }
                    if asc_changed {
                        self.put(asc_to.clone(), &asc_by)?;
                        v.set("ActionSeqContainer", Node::Str(work(&asc_to)));
                        sched_changed = true;
                    }
                }
            }
            if sched_changed {
                self.put(sched_to.clone(), &sched_by)?;
                sched_new_work = Some(work(&sched_to));
            }
        }

        if !main_changed && sched_new_work.is_none() {
            return Ok(());
        }
        let (bto, mut by): (String, Byml) = self.copy(&bsa_src)?;
        if main_changed {
            let prefix: &str = main_work.rsplit_once('/').map(|(p, _)| p).unwrap_or("Work/AI/Root/Enemy");
            let new_main: String = format!("AI/{}.action.root.ainb", self.class);
            let new_main_work: String = format!("{prefix}/{}.action.root.ain", self.class);
            retitle(&mut main_g, ai_stem(&new_main));
            rb::sound(&main_g, format_args!("enemy sizes skullfloortulla action: "), "; ")?;
            self.out.push(Entry { name: new_main, data: main_g.write()? });
            by.root.set(ACTION_MAIN_KEY, Node::Str(new_main_work));
        }
        if let Some(sw) = sched_new_work {
            by.root.set(SCHED_PARAM_KEY, Node::Str(sw));
        }
        self.put(bto.clone(), &by)?;
        self.comps.push((BSA_KEY, format!("?{bto}")));
        Ok(())
    }
}

fn scale_f32_in(a: &mut Ainb, i: usize, name: &str, s: f32) -> Res<()> {
    let Some(g) = a.find_in(i, 2, name) else {
        return Ok(());
    };
    let Some(x) = a.input(2, g) else {
        return Ok(());
    };
    if x.val.len() != 4 {
        return Ok(());
    }
    let old: f32 = f32::from_le_bytes([x.val[0], x.val[1], x.val[2], x.val[3]]);
    a.force_f32(i, name, old * s)?;
    Ok(())
}

fn scale_dodongo_basic(a: &mut Ainb, s: f32) -> Res<()> {
    for i in a.find_els("ExecuteShooterPrepare") {
        scale_f32_in(a, i, "PrepareScale", s)?;
    }
    for i in a.find_els("OneShotXLinkSetMtx") {
        if let Some(g) = a.find_in(i, 4, "Scale") {
            let mut v: [u8; 12] = [0u8; 12];
            v[0..4].copy_from_slice(&s.to_le_bytes());
            v[4..8].copy_from_slice(&s.to_le_bytes());
            v[8..12].copy_from_slice(&s.to_le_bytes());
            a.set_in_val(4, g, &v)?;
            a.set_in_flags(4, g, AI_CONST_FLAG)?;
        }
    }
    for i in a.find_els("SelectorMathLessOrEqualF32") {
        scale_f32_in(a, i, "F32Base", s)?;
    }
    for i in a.find_els("ExecuteBlackboardSetF32") {
        if a.prop_str(i, "BlackboardKey") == Some("ChemicalOffsetZ") {
            scale_f32_in(a, i, "F32", s)?;
        }
    }
    Ok(())
}

pub fn clone_pack_entries(base_entries: &[Entry], base_kind: &str, spec: &SizeSpec, global: GlobalScale) -> Res<Vec<Entry>> {
    let class: &str = &spec.actor;
    let actor: String = pk::actor_file(base_kind);
    entry(base_entries, &actor)?;
    if base_entries.iter().any(|e| e.name == pk::actor_file(class)) {
        return Err(E::Msg(format!("enemy sizes: the {base_kind} pack already holds {class}")));
    }
    let mut j: Job = Job { base: base_entries, kind: base_kind, class, spec, global, actor, out: Vec::new(), comps: Vec::new() };
    j.model()?;
    j.physics()?;
    j.life()?;
    j.table()?;
    j.interval()?;
    j.sense()?;
    j.slope()?;
    j.attention()?;
    j.dodongo_fire_ai()?;
    j.skullfloortulla_ai()?;
    if let Some(e) = j.out.iter().find(|e| base_entries.iter().any(|b| b.name == e.name)) {
        return Err(E::Msg(format!("enemy sizes: {class} would overwrite the shared file {}", e.name)));
    }
    let comps: Vec<(&str, String)> = j.comps.iter().map(|(k, v)| (*k, v.clone())).collect();
    let own: Entry = Entry { name: pk::actor_file(class), data: pk::actor_param_with(base_kind, &comps)? };
    let mut all: Vec<Entry> = base_entries.to_vec();
    all.push(own);
    all.extend(j.out);
    Ok(all)
}

pub fn build_clones(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, requests: &[(&str, &SizeSpec)], global: GlobalScale) -> Res<Made> {
    let mut m: Made = Made::default();
    let (iraw, iid): (Vec<u8>, u32) = pk::current(rf, have, ACTOR_INFO)?;
    let (graw, gid): (Vec<u8>, u32) = pk::current(rf, have, GAME_ACTOR_INFO)?;
    let (traw, tid): (Vec<u8>, u32) = pk::current(rf, have, TAG)?;
    let mut info: Byml = Byml::parse(&iraw)?;
    let mut game: Byml = Byml::parse(&graw)?;
    let mut tag: Table = Table::parse(&traw)?;
    for (kind, spec) in requests {
        let class: &str = &spec.actor;
        let path: String = pk::pack_of(class);
        if rf.has(&path)? || m.outs.iter().any(|o| o.path == path) {
            return Err(E::Msg(format!("enemy sizes: {class} is already a pack")));
        }
        let bz: Vec<u8> = match have(&pk::pack_of(kind)) {
            Some(z) => z,
            None => rf.read(&pk::pack_of(kind))?,
        };
        let braw: Vec<u8> = rf.zs.decompress(&bz)?;
        let base: Vec<Entry> = sarc::parse(&braw)?;
        let pid: u32 = dict_id(&bz).unwrap_or(PACK_DICT);
        let near: Vec<(String, usize)> = base.iter().map(|e| (e.name.clone(), e.data.len())).collect();
        let es: Vec<Entry> = clone_pack_entries(&base, kind, spec, global)?;
        let raw: Vec<u8> = sarc::write(&es)?;
        for e in es.iter().filter(|e| !base.iter().any(|b| b.name == e.name)) {
            let own: u32 = file_size(rst, &near, &e.name, e.data.len())?;
            let sz: u32 = if e.name.ends_with(".bgyml") { sh::chain_size(rst, &e.data, own)? } else { own };
            m.sizes.push((e.name.clone(), sz));
        }
        m.sizes.push((path.clone(), pack_size(raw.len())?));
        m.outs.push(Out { path, z: zs::compress_raw(&raw, Some(pid))?, old: 0, new: raw.len() });
        pk::rows(&mut info, &mut game, kind, class, braw.len(), raw.len())?;
        pk::tags(&mut tag, kind, class)?;
    }
    for (p, y, old, id) in [(ACTOR_INFO, &info, iraw.len(), iid), (GAME_ACTOR_INFO, &game, graw.len(), gid)] {
        let out: Vec<u8> = y.write()?;
        m.outs.push(Out { path: p.to_string(), z: zs::compress_raw(&out, Some(id))?, old, new: out.len() });
    }
    let tout: Vec<u8> = tag.write()?;
    m.outs.push(Out { path: TAG.to_string(), z: zs::compress_raw(&tout, Some(tid))?, old: traw.len(), new: tout.len() });
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap as Map;

    use crate::ainb::{Ainb, Input};
    use crate::custom_enemies as ce;
    use crate::difficulty::size_data::{table, Overrides, SizeTable, Tier};
    use crate::difficulty::size_shapes::{physics_file, set_file, SHAPE_DIR, SHAPE_EXT};
    use crate::json::{self as js, Json as J};
    use crate::rsizetable;

    const KIND: &str = "Enemy_A";
    const CLASS: &str = "Enemy_C_XL_A";
    const MODEL: &str = "Component/ModelInfo/Enemy_A.engine__component__ModelInfo.bgyml";
    const LIFE: &str = "Component/LifeParam/Enemy_A.game__component__LifeParam.bgyml";
    const LIFE_UP: &str = "Component/LifeParam/Default.game__component__LifeParam.bgyml";
    const LIFE_PARAMS: &str = "Life/LifeParameters/Enemy_A.game__life__LifeParameters.bgyml";
    const TABLE: &str = "GameParameter/GameParameterTable/Enemy_A.engine__actor__GameParameterTable.bgyml";
    const ATTACK: &str = "GameBalance/AttackParam/Enemy_A.game__gamebalance__AttackParam.bgyml";
    const MOVE: &str = "BSA/MovementParam/Enemy_A.game__bsa__MovementParam.bgyml";
    const BALANCE: &str = "Component/GameBalanceClientParam/Enemy_A.game__component__GameBalanceClientParam.bgyml";
    const INTERVAL: &str = "GameBalance/AttackInterval/Default.game__gamebalance__AttackInterval.bgyml";
    const SENSE_FILE: &str = "Component/PerceptionReceiverParam/Enemy_A.game__component__PerceptionReceiverParam.bgyml";

    fn k(s: &str, n: Node) -> (String, Node) {
        (s.to_string(), n)
    }

    fn bytes(n: Node) -> Vec<u8> {
        Byml { root: n, version: 7, big: false }.write().unwrap()
    }

    fn xyz(x: f32, y: f32, z: f32) -> Node {
        Node::Map(vec![k("X", Node::F32(x)), k("Y", Node::F32(y)), k("Z", Node::F32(z))])
    }

    fn spec(scale: f64, mult: f64) -> SizeSpec {
        SizeSpec {
            actor: CLASS.to_string(),
            scale,
            hp_mult: mult,
            damage_mult: mult,
            speed_mult: mult,
            turn_speed_mult: mult,
            attack_interval_mult: mult,
            sight_mult: mult,
            hand_tuned: false,
            overrides: Overrides { color_frame: None, hp: None, damage: None, pins: Vec::new() },
        }
    }

    fn shape(kind: &str) -> Vec<u8> {
        bytes(Node::Map(vec![k(kind, Node::Arr(vec![Node::Map(vec![k("Radius", Node::F32(0.5))])]))]))
    }

    fn pack(shape_kind: &str, life: i32) -> Vec<Entry> {
        let shape_file: String = format!("{SHAPE_DIR}Enemy_A_Body{SHAPE_EXT}");
        let comps: Vec<(String, Node)> = [(MODEL_KEY, MODEL.to_string()), (PHYSICS_KEY, physics_file(KIND)), (LIFE_KEY, LIFE.to_string()), (TABLE_KEY, TABLE.to_string()), (BALANCE_KEY, BALANCE.to_string()), (SENSE_KEY, SENSE_FILE.to_string())]
            .into_iter()
            .map(|(a, b)| k(a, Node::Str(format!("?{b}"))))
            .collect();
        let anim: Node = Node::Map(vec![k("Fmab", Node::Str("Work/Model/A_Color.fmab".to_string()))]);
        let row: Node = Node::Map(vec![k("FilePath", Node::Str(work(&shape_file)))]);
        let table: Node = Node::Map(vec![k("Components", Node::Map(vec![k(ATTACK_COMP, Node::Str(format!("?{ATTACK}"))), k(MOVE_COMP, Node::Str(format!("?{MOVE}")))]))]);
        let moves: Node = Node::Map(vec![k("WalkRotateSpeed", Node::F32(240.0)), k("WalkSpeed", Node::F32(3.0)), k("WalkSpeedApproachRatio", Node::F32(0.1))]);
        let ints: Node = Node::Map(vec![k("LongIntervalMin", Node::F32(4.0)), k("ShortIntervalMax", Node::F32(60.0)), k("ShortIntervalMin", Node::F32(15.0))]);
        let sight: Node = Node::Map(vec![k(SIGHT, Node::Map(vec![k("DiscoverAngle", Node::F32(-1.0)), k("DiscoverHorizontalRange", Node::F32(50.0))]))]);
        vec![
            Entry { name: pk::actor_file(KIND), data: bytes(Node::Map(vec![k("Components", Node::Map(comps))])) },
            Entry { name: MODEL.to_string(), data: bytes(Node::Map(vec![k("DebugModelScale", xyz(2.0, 2.0, 2.0)), k("ModelVariationAnims", Node::Arr(vec![anim]))])) },
            Entry { name: shape_file, data: shape(shape_kind) },
            Entry { name: set_file(KIND), data: bytes(Node::Map(vec![k("ShapeNamePathAry", Node::Arr(vec![row]))])) },
            Entry { name: physics_file(KIND), data: bytes(Node::Map(vec![k("ControllerSetPath", Node::Str(work(&set_file(KIND))))])) },
            Entry { name: LIFE_UP.to_string(), data: bytes(Node::Map(vec![k("IsDamagedWhileInvincibile", Node::Bool(true))])) },
            Entry { name: LIFE.to_string(), data: bytes(Node::Map(vec![k("$parent", Node::Str(work(LIFE_UP))), k("LifeParameters", Node::Str(work(LIFE_PARAMS)))])) },
            Entry { name: LIFE_PARAMS.to_string(), data: bytes(Node::Map(vec![k("MaxLife", Node::I32(life))])) },
            Entry { name: TABLE.to_string(), data: bytes(table) },
            Entry { name: ATTACK.to_string(), data: bytes(Node::Map(vec![k("BaseAttackPower", Node::I32(2))])) },
            Entry { name: MOVE.to_string(), data: bytes(moves) },
            Entry { name: BALANCE.to_string(), data: bytes(Node::Map(vec![k(INTERVAL_KEY, Node::Str(work(INTERVAL)))])) },
            Entry { name: INTERVAL.to_string(), data: bytes(ints) },
            Entry { name: SENSE_FILE.to_string(), data: bytes(sight) },
        ]
    }

    fn read(es: &[Entry], p: &str) -> Byml {
        Byml::parse(&es.iter().find(|e| e.name == p).unwrap_or_else(|| panic!("{p} missing")).data).unwrap()
    }

    fn near(n: Option<&Node>, want: f32) {
        match n {
            Some(Node::F32(v)) => assert!((v - want).abs() < 1e-4, "{v} against {want}"),
            other => panic!("{other:?} against {want}"),
        }
    }

    fn reference(es: &[Entry], key: &str) -> Option<String> {
        read(es, &pk::actor_file(CLASS)).root.get("Components").and_then(|c| c.get(key)).and_then(Node::as_str).map(|s| s.to_string())
    }

    #[test]
    fn life_rounds_clamps_stacks_and_takes_an_exact_override() {
        let g: GlobalScale = GlobalScale::default();
        assert_eq!(life_of(18, &spec(1.5, 1.5), g), Some(27));
        assert_eq!(life_of(90, &spec(2.0, 2.0), g), Some(99));
        assert_eq!(life_of(1, &spec(0.5, 0.3), g), Some(1));
        assert_eq!(life_of(100, &spec(2.0, 2.0), g), None);
        assert_eq!(life_of(0, &spec(2.0, 2.0), g), None);
        assert_eq!(life_of(10, &spec(1.5, 1.5), GlobalScale { hp: 2.0, damage: 1.0, speed: 1.0 }), Some(30));
        let mut exact: SizeSpec = spec(1.5, 1.5);
        exact.overrides.hp = Some(7);
        assert_eq!(life_of(18, &exact, g), Some(7));
        assert_eq!(life_of(150, &exact, g), Some(7));
    }

    #[test]
    fn damage_rounds_never_drops_below_one_stacks_and_takes_an_exact_override() {
        let g: GlobalScale = GlobalScale::default();
        assert_eq!(damage_of(2, &spec(1.5, 1.25), g), Some(3));
        assert_eq!(damage_of(1, &spec(0.5, 0.3), g), Some(1));
        assert_eq!(damage_of(0, &spec(1.5, 2.0), g), None);
        assert_eq!(damage_of(4, &spec(1.5, 1.5), GlobalScale { hp: 1.0, damage: 0.5, speed: 1.0 }), Some(3));
        let mut exact: SizeSpec = spec(1.5, 1.25);
        exact.overrides.damage = Some(9);
        assert_eq!(damage_of(2, &exact, g), Some(9));
        assert_eq!(damage_of(0, &exact, g), Some(9));
    }

    #[test]
    fn intervals_round_keep_five_frames_and_leave_disabled_ones() {
        assert_eq!(interval_of(15.0, 0.2), 5.0);
        assert_eq!(interval_of(60.0, 1.5), 90.0);
        assert_eq!(interval_of(15.0, 1.1), 17.0);
        assert_eq!(interval_of(0.0, 2.0), 0.0);
        assert_eq!(interval_of(-1.0, 2.0), -1.0);
    }

    #[test]
    fn speeds_split_movement_from_turning_and_stack_with_the_global_speed() {
        let mut s: SizeSpec = spec(1.5, 0.8);
        s.turn_speed_mult = 0.5;
        let g: GlobalScale = GlobalScale { hp: 1.0, damage: 1.0, speed: 2.0 };
        assert_eq!(speed_of("WalkSpeed", 3.0, &s, g), Some(3.0 * 0.8 * 2.0));
        assert_eq!(speed_of("WalkRotateSpeed", 240.0, &s, g), Some(120.0));
        assert_eq!(speed_of("WalkSpeedApproachRatio", 0.1, &s, g), None);
    }

    #[test]
    fn a_synthetic_pack_clones_every_lever_under_the_clone_name() {
        let base: Vec<Entry> = pack("Capsule", 18);
        let mut s: SizeSpec = spec(1.5, 2.0);
        s.overrides.color_frame = Some(3.0);
        let out: Vec<Entry> = clone_pack_entries(&base, KIND, &s, GlobalScale::default()).unwrap();
        assert_eq!(&out[..base.len()], &base[..]);
        for e in &out[base.len()..] {
            assert!(e.name.contains(CLASS), "{}", e.name);
        }
        let model: String = format!("Component/ModelInfo/{CLASS}.engine__component__ModelInfo.bgyml");
        assert_eq!(reference(&out, MODEL_KEY), Some(format!("?{model}")));
        let m: Byml = read(&out, &model);
        near(m.root.get("DebugModelScale").and_then(|v| v.get("Y")), 3.0);
        near(m.root.get("ModelVariationAnims").and_then(Node::as_arr).and_then(|a| a[0].get("Frame")), 3.0);
        assert_eq!(reference(&out, PHYSICS_KEY), Some(format!("?{}", physics_file(CLASS))));
        let body: Byml = read(&out, &format!("{SHAPE_DIR}{CLASS}_Body{SHAPE_EXT}"));
        near(body.root.get("Capsule").and_then(Node::as_arr).and_then(|a| a[0].get("Radius")), 0.75);
        let life: String = format!("Component/LifeParam/{CLASS}.game__component__LifeParam.bgyml");
        assert_eq!(reference(&out, LIFE_KEY), Some(format!("?{life}")));
        let lp: String = format!("Life/LifeParameters/{CLASS}.game__life__LifeParameters.bgyml");
        assert_eq!(read(&out, &life).root.get("LifeParameters").and_then(Node::as_str), Some(work(&lp).as_str()));
        assert_eq!(read(&out, &life).root.get("$parent").and_then(Node::as_str), Some(work(LIFE_UP).as_str()));
        assert_eq!(read(&out, &lp).root.get("MaxLife"), Some(&Node::I32(36)));
        let table: String = format!("GameParameter/GameParameterTable/{CLASS}.engine__actor__GameParameterTable.bgyml");
        assert_eq!(reference(&out, TABLE_KEY), Some(format!("?{table}")));
        let attack: String = format!("GameBalance/AttackParam/{CLASS}.game__gamebalance__AttackParam.bgyml");
        let moves: String = format!("BSA/MovementParam/{CLASS}.game__bsa__MovementParam.bgyml");
        let t: Byml = read(&out, &table);
        assert_eq!(t.root.get("Components").and_then(|c| c.get(ATTACK_COMP)).and_then(Node::as_str), Some(format!("?{attack}").as_str()));
        assert_eq!(t.root.get("Components").and_then(|c| c.get(MOVE_COMP)).and_then(Node::as_str), Some(format!("?{moves}").as_str()));
        assert_eq!(read(&out, &attack).root.get("BaseAttackPower"), Some(&Node::I32(4)));
        let mv: Byml = read(&out, &moves);
        near(mv.root.get("WalkSpeed"), 6.0);
        near(mv.root.get("WalkRotateSpeed"), 480.0);
        near(mv.root.get("WalkSpeedApproachRatio"), 0.1);
        let interval: String = format!("GameBalance/AttackInterval/{CLASS}.game__gamebalance__AttackInterval.bgyml");
        let gbc: String = format!("Component/GameBalanceClientParam/{CLASS}.game__component__GameBalanceClientParam.bgyml");
        assert_eq!(reference(&out, BALANCE_KEY), Some(format!("?{gbc}")));
        assert_eq!(read(&out, &gbc).root.get(INTERVAL_KEY).and_then(Node::as_str), Some(work(&interval).as_str()));
        let iv: Byml = read(&out, &interval);
        near(iv.root.get("ShortIntervalMin"), 30.0);
        near(iv.root.get("ShortIntervalMax"), 120.0);
        near(iv.root.get("LongIntervalMin"), 8.0);
        let shared: &Entry = out.iter().find(|e| e.name == INTERVAL).unwrap();
        assert_eq!(shared.data, base.iter().find(|e| e.name == INTERVAL).unwrap().data);
        let sense: String = format!("Component/PerceptionReceiverParam/{CLASS}.game__component__PerceptionReceiverParam.bgyml");
        assert_eq!(reference(&out, SENSE_KEY), Some(format!("?{sense}")));
        let sight: Byml = read(&out, &sense);
        near(sight.root.get(SIGHT).and_then(|v| v.get("DiscoverHorizontalRange")), 100.0);
        near(sight.root.get(SIGHT).and_then(|v| v.get("DiscoverAngle")), -1.0);
        assert_eq!(read(&out, &pk::actor_file(CLASS)).root.get("$parent").and_then(Node::as_str), Some(work(&pk::actor_file(KIND)).as_str()));
    }

    #[test]
    fn a_shared_interval_is_never_edited_in_place_and_a_small_clone_keeps_five_frames() {
        let base: Vec<Entry> = pack("Sphere", 18);
        let mut s: SizeSpec = spec(0.5, 0.1);
        s.actor = "Enemy_C_XS_A".to_string();
        let out: Vec<Entry> = clone_pack_entries(&base, KIND, &s, GlobalScale::default()).unwrap();
        let iv: Byml = read(&out, "GameBalance/AttackInterval/Enemy_C_XS_A.game__gamebalance__AttackInterval.bgyml");
        near(iv.root.get("ShortIntervalMin"), 5.0);
        near(iv.root.get("ShortIntervalMax"), 6.0);
        assert_eq!(read(&out, "Life/LifeParameters/Enemy_C_XS_A.game__life__LifeParameters.bgyml").root.get("MaxLife"), Some(&Node::I32(2)));
        for b in &base {
            assert_eq!(out.iter().filter(|e| e.name == b.name).count(), 1, "{}", b.name);
            assert_eq!(out.iter().find(|e| e.name == b.name).unwrap().data, b.data, "{}", b.name);
        }
    }

    #[test]
    fn scripted_life_is_left_to_the_base_file() {
        let base: Vec<Entry> = pack("Capsule", 150);
        let out: Vec<Entry> = clone_pack_entries(&base, KIND, &spec(1.5, 2.0), GlobalScale::default()).unwrap();
        assert_eq!(reference(&out, LIFE_KEY), None);
        assert!(!out.iter().any(|e| e.name.starts_with("Life/LifeParameters/Enemy_C_")));
    }

    #[test]
    fn an_unknown_phive_shape_or_a_missing_physics_file_refuses_the_whole_clone() {
        let mesh: Vec<Entry> = pack("Mesh", 18);
        assert!(clone_pack_entries(&mesh, KIND, &spec(1.5, 1.5), GlobalScale::default()).unwrap_err().to_string().contains("Mesh"));
        let gone: Vec<Entry> = pack("Capsule", 18).into_iter().filter(|e| e.name != physics_file(KIND)).collect();
        assert!(clone_pack_entries(&gone, KIND, &spec(1.5, 1.5), GlobalScale::default()).is_err());
    }

    #[test]
    fn a_colour_override_without_an_animation_or_an_existing_clone_is_refused() {
        let mut base: Vec<Entry> = pack("Capsule", 18);
        base[1].data = bytes(Node::Map(vec![k("FmdbName", Node::Str("A".to_string()))]));
        let plain: Vec<Entry> = clone_pack_entries(&base, KIND, &spec(1.5, 1.5), GlobalScale::default()).unwrap();
        near(read(&plain, &format!("Component/ModelInfo/{CLASS}.engine__component__ModelInfo.bgyml")).root.get("DebugModelScale").and_then(|v| v.get("X")), 1.5);
        let mut s: SizeSpec = spec(1.5, 1.5);
        s.overrides.color_frame = Some(2.0);
        assert!(clone_pack_entries(&base, KIND, &s, GlobalScale::default()).is_err());
        assert!(clone_pack_entries(&plain, KIND, &spec(1.5, 1.5), GlobalScale::default()).is_err());
    }

    const KINDS: &str = include_str!("../../../../data/enemy_kinds.json");

    fn s<T: std::fmt::Display>(e: T) -> String {
        e.to_string()
    }

    fn staged(rf: &mut Romfs, rst: &Rst, kind: &str) -> Res<Made> {
        let none = |_: &str| -> Option<Vec<u8>> { None };
        let one: &[&str] = &[kind];
        match kind {
            "Enemy_C_Anubis" => ce::anubis::stage(rf, &none, rst),
            "Enemy_C_BeamosLongRange" => ce::beamos::stage(rf, &none, rst),
            "Enemy_C_BigOcto" => ce::big_octo::stage(rf, &none, rst, one),
            "Enemy_C_BombchuGibdo" => ce::bombchu_gibdo::stage(rf, &none, rst, &ce::bombchu_gibdo::Config::default()),
            "Enemy_C_BongoHand" => ce::bongo_hand::stage(rf, &none, rst, &ce::bongo_hand::Config::default()),
            "Enemy_C_DarkLink" => ce::darklink::stage(rf, &none, rst),
            k if k.starts_with("Enemy_C_DeadHand") => ce::dead_hand::stage(rf, &none, rst, one),
            "Enemy_C_Dodongo" => ce::dodongo::stage(rf, &none, rst),
            "Enemy_C_FlareDancer" => ce::flare_dancer::stage(rf, &none, rst),
            "Enemy_C_FloormasterMini" => ce::floormaster_mini::stage(rf, &none, rst),
            "Enemy_C_Gerudo" => ce::gerudo::stage(rf, &none, rst),
            "Enemy_C_GuayFlock" => ce::guay::stage(rf, &none, rst, one),
            "Enemy_C_KamikazeKeese" => ce::kamikaze_keese::stage(rf, &none, rst, &ce::kamikaze_keese::Config::default()),
            "Enemy_C_MiddleBossLizalfos" => ce::middle_boss_lizalfos::stage(rf, &none, rst),
            "Enemy_C_MimicGossipStone" => ce::gossip_missile::stage(rf, &none, rst, &ce::gossip_missile::Config::default()),
            "Enemy_C_MoblinClub" => ce::moblin_club::stage(rf, &none, rst),
            "Enemy_C_MoblinSpear" => ce::moblin_spear::stage(rf, &none, rst),
            "Enemy_C_SkullKid" => ce::skull_kid::stage(rf, &none, rst),
            "Enemy_C_Skullfloortulla" => ce::skullwalltula::stage(rf, &none, rst),
            "Enemy_C_Tailpasaran" => ce::tailpasaran::stage(rf, &none, rst),
            "Enemy_C_TitanTektite" => ce::titan_tektite::stage(rf, &none, rst, one),
            "Enemy_C_Wallmaster" => ce::wallmaster::stage(rf, &none, rst),
            k if k.starts_with("Enemy_C_Bubble") => ce::bubble::stage(rf, &none, rst, one),
            k if k.starts_with("Enemy_C_Knuckle") => ce::knuckles::stage(rf, &none, rst, one, false),
            k if k.starts_with("Enemy_C_Leever") => ce::leevers::stage(rf, &none, rst, one),
            k if k.starts_with("Enemy_C_Poe") => ce::poe::stage(rf, &none, rst, one),
            k if k.starts_with("Enemy_C_Stalchild") => ce::stalchild::stage(rf, &none, rst, one),
            k if k.starts_with("Enemy_C_Tektite") => ce::tektites::stage(rf, &none, rst, one),
            _ => Err(E::Msg(format!("survey: no stager for {kind}"))),
        }
    }

    fn scales(es: &[Entry], actor: &str) -> Result<Vec<f64>, String> {
        let src: String = comp(es, actor, MODEL_KEY).map_err(s)?.ok_or("no model file")?;
        let ys: Vec<Byml> = chain(es, &src).map_err(s)?;
        let old: Option<&Node> = find(&ys, &["DebugModelScale"]);
        Ok(["X", "Y", "Z"].iter().map(|k| old.and_then(|o| o.get(k)).and_then(num).unwrap_or(1.0)).collect())
    }

    fn lens(n: &Node, inside: bool, out: &mut Vec<f64>) {
        match n {
            Node::F32(v) if inside => out.push(*v as f64),
            Node::Map(m) => m.iter().for_each(|(k, v)| lens(v, inside || sh::LENGTHS.contains(&k.as_str()), out)),
            Node::Arr(a) => a.iter().for_each(|v| lens(v, inside, out)),
            _ => {}
        }
    }

    fn shapes(es: &[Entry], actor: &str) -> Result<Vec<Vec<f64>>, String> {
        let ph: String = comp(es, actor, PHYSICS_KEY).map_err(s)?.ok_or("no physics file")?;
        let p: Byml = Byml::parse(&entry(es, &ph).map_err(s)?.data).map_err(s)?;
        let set: String = p.root.get("ControllerSetPath").and_then(Node::as_str).and_then(unwork).ok_or("no controller set")?;
        let y: Byml = sh::controller_set(es, actor, &set).map_err(s)?;
        let list: &[Node] = y.root.get("ShapeNamePathAry").and_then(Node::as_arr).ok_or("no shape list")?;
        let mut out: Vec<Vec<f64>> = Vec::new();
        for row in list {
            let at: String = row.get("FilePath").and_then(Node::as_str).and_then(unwork).ok_or("bad shape path")?;
            if at.contains("_Atk_Bullet.") {
                continue;
            }
            let mut y: Byml = sh::flat_shape(es, &entry(es, &at).map_err(s)?.data).map_err(s)?;
            if let Some(Node::Arr(spheres)) = y.root.get_mut("Sphere") {
                for sp in spheres.iter_mut() {
                    if sp.get("Radius").is_none() {
                        sp.set("Radius", Node::F32(1.0));
                    }
                }
            }
            let mut v: Vec<f64> = Vec::new();
            lens(&y.root, false, &mut v);
            out.push(v);
        }
        Ok(out)
    }

    fn life_at(es: &[Entry], actor: &str) -> Result<Option<i32>, String> {
        let Some(src) = comp(es, actor, LIFE_KEY).map_err(s)? else { return Ok(None) };
        let ys: Vec<Byml> = chain(es, &src).map_err(s)?;
        let Some(lp) = find(&ys, &["LifeParameters"]).and_then(Node::as_str).and_then(unwork) else { return Ok(None) };
        let ls: Vec<Byml> = chain(es, &lp).map_err(s)?;
        Ok(match find(&ls, &["MaxLife"]) {
            Some(Node::I32(v)) => Some(*v),
            _ => None,
        })
    }

    fn table_file(es: &[Entry], actor: &str, key: &str) -> Result<Option<Vec<Byml>>, String> {
        let Some(t) = comp(es, actor, TABLE_KEY).map_err(s)? else { return Ok(None) };
        let Some(f) = comp(es, &t, key).map_err(s)? else { return Ok(None) };
        chain(es, &f).map(Some).map_err(s)
    }

    fn numbers(ys: &[Byml], at: &[&str], pick: fn(&str) -> bool) -> Vec<(String, f64, bool)> {
        let mut out: Vec<(String, f64, bool)> = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        for y in ys {
            let Some(Node::Map(m)) = at.iter().try_fold(&y.root, |n, k| n.get(k)) else { continue };
            for (k, v) in m.iter() {
                if !pick(k) || seen.contains(k) {
                    continue;
                }
                seen.push(k.clone());
                if let Some(x) = num(v) {
                    out.push((k.clone(), x, matches!(v, Node::I32(_) | Node::U32(_))));
                }
            }
        }
        out
    }

    fn interval_at(es: &[Entry], actor: &str) -> Result<Vec<(String, f64, bool)>, String> {
        let Some(g) = comp(es, actor, BALANCE_KEY).map_err(s)? else { return Ok(Vec::new()) };
        let gs: Vec<Byml> = chain(es, &g).map_err(s)?;
        let Some(iv) = find(&gs, &[INTERVAL_KEY]).and_then(Node::as_str).and_then(unwork) else { return Ok(Vec::new()) };
        Ok(numbers(&chain(es, &iv).map_err(s)?, &[], |k| k.contains("Interval")))
    }

    fn sight_at(es: &[Entry], actor: &str) -> Result<Vec<(String, f64, bool)>, String> {
        let Some(src) = comp(es, actor, SENSE_KEY).map_err(s)? else { return Ok(Vec::new()) };
        Ok(numbers(&chain(es, &src).map_err(s)?, &[SIGHT], |_| true))
    }

    fn same(what: &str, got: &[(String, f64, bool)], want: &[(String, f64, bool)], f: &dyn Fn(&str, f64) -> f64) -> Result<(), String> {
        for (k, b, int) in want {
            let e: f64 = f(k, *b);
            let g: f64 = got.iter().find(|x| &x.0 == k).map(|x| x.1).ok_or(format!("{what} {k} is missing"))?;
            let tol: f64 = if *int { 0.51 } else { e.abs() * 1e-4 + 1e-4 };
            if (g - e).abs() > tol {
                return Err(format!("{what} {k} is {g}, want {e}"));
            }
        }
        Ok(())
    }

    fn added<'a>(base: &[Entry], es: &'a [Entry]) -> Vec<&'a Entry> {
        es.iter().filter(|e| !base.iter().any(|b| b.name == e.name)).collect()
    }

    fn check(base: &[Entry], es: &[Entry], kind: &str, spec: &SizeSpec) -> Result<(), String> {
        let g: GlobalScale = GlobalScale::default();
        let (ba, ca): (String, String) = (pk::actor_file(kind), pk::actor_file(&spec.actor));
        for b in base {
            let hits: Vec<&Entry> = es.iter().filter(|e| e.name == b.name).collect();
            if hits.len() != 1 || hits[0].data != b.data {
                return Err(format!("the base entry {} changed", b.name));
            }
        }
        let new: Vec<&Entry> = added(base, es);
        if new.is_empty() {
            return Err("the clone added no files".to_string());
        }
        for (i, e) in new.iter().enumerate() {
            if new.iter().take(i).any(|o| o.name == e.name) {
                return Err(format!("{} is written twice", e.name));
            }
        }
        let (bs, cs): (Vec<f64>, Vec<f64>) = (scales(base, &ba)?, scales(es, &ca)?);
        for (b, c) in bs.iter().zip(&cs) {
            if (c - b * spec.scale).abs() > 1e-4 * (b * spec.scale).abs() + 1e-5 {
                return Err(format!("DebugModelScale is {cs:?}, base {bs:?}"));
            }
        }
        let (bp, cp): (Vec<Vec<f64>>, Vec<Vec<f64>>) = (shapes(base, &ba)?, shapes(es, &ca)?);
        if bp.len() != cp.len() || bp.iter().zip(&cp).any(|(b, c)| b.len() != c.len()) {
            return Err("the shape list changed shape".to_string());
        }
        for (b, c) in bp.iter().flatten().zip(cp.iter().flatten()) {
            let w: f64 = b * spec.scale;
            if (c - w).abs() > w.abs() * 1e-4 + 1e-5 {
                return Err(format!("a shape length is {c}, want {w}"));
            }
        }
        if let Some(b) = life_at(base, &ba)? {
            let w: i32 = life_of(b, spec, g).unwrap_or(b);
            if life_at(es, &ca)? != Some(w) {
                return Err(format!("MaxLife is {:?}, want {w}", life_at(es, &ca)?));
            }
        }
        if let Some(bys) = table_file(base, &ba, ATTACK_COMP)? {
            if let Some(Node::I32(b)) = find(&bys, &["BaseAttackPower"]) {
                let w: i32 = damage_of(*b, spec, g).unwrap_or(*b);
                let cys: Vec<Byml> = table_file(es, &ca, ATTACK_COMP)?.ok_or("the attack file is gone")?;
                if find(&cys, &["BaseAttackPower"]) != Some(&Node::I32(w)) {
                    return Err(format!("BaseAttackPower is {:?}, want {w}", find(&cys, &["BaseAttackPower"])));
                }
            }
        }
        if let Some(bys) = table_file(base, &ba, MOVE_COMP)? {
            let cys: Vec<Byml> = table_file(es, &ca, MOVE_COMP)?.ok_or("the movement file is gone")?;
            let speed = |k: &str, v: f64| speed_of(k, v, spec, g).unwrap_or(v);
            same("MovementParam", &numbers(&cys, &[], |k| k.ends_with("Speed")), &numbers(&bys, &[], |k| k.ends_with("Speed")), &speed)?;
        }
        let gap = |_: &str, v: f64| interval_of(v, spec.attack_interval_mult);
        same("AttackInterval", &interval_at(es, &ca)?, &interval_at(base, &ba)?, &gap)?;
        let sight = |k: &str, v: f64| if SIGHT_RANGES.contains(&k) && v > 0.0 { v * spec.sight_mult } else { v };
        let bsight: Vec<(String, f64, bool)> = sight_at(base, &ba)?;
        same("SightParam", &sight_at(es, &ca)?, &bsight, &sight)?;
        if bsight.iter().any(|x| SIGHT_RANGES.contains(&x.0.as_str()) && x.1 > 0.0) {
            let own: String = comp(es, &ca, SENSE_KEY).map_err(s)?.ok_or("no sense file")?;
            let y: Byml = Byml::parse(&entry(es, &own).map_err(s)?.data).map_err(s)?;
            let mine: Vec<(String, f64, bool)> = numbers(&[y], &[SIGHT], |_| true);
            if let Some(k) = bsight.iter().find(|b| !mine.iter().any(|m| m.0 == b.0)) {
                return Err(format!("the clone SightParam map drops {}", k.0));
            }
        }
        attention_kept(base, es, kind, spec)
    }

    fn attention_at(es: &[Entry], actor: &str) -> Result<Vec<Byml>, String> {
        let src: String = comp(es, actor, ATTENTION_KEY).map_err(s)?.ok_or("no attention file")?;
        chain(es, &src).map_err(s)
    }

    fn attention_kept(base: &[Entry], es: &[Entry], kind: &str, spec: &SizeSpec) -> Result<(), String> {
        let bys: Vec<Byml> = attention_at(base, &pk::actor_file(kind))?;
        let cys: Vec<Byml> = attention_at(es, &pk::actor_file(&spec.actor))?;
        let (mut bk, mut ck): (Vec<String>, Vec<String>) = (keys(&bys), keys(&cys));
        bk.sort();
        ck.sort();
        if bk != ck {
            return Err(format!("the attention keys are {ck:?}, want {bk:?}"));
        }
        for k in &bk {
            let (b, c): (Option<&Node>, Option<&Node>) = (find(&bys, &[k]), find(&cys, &[k]));
            if !["NaviPosYOffset", "NextAttentionPosYOffset", "CursorYOffset"].contains(&k.as_str()) {
                if b != c {
                    return Err(format!("{k} is {c:?}, want {b:?}"));
                }
                continue;
            }
            let w: f64 = b.and_then(num).ok_or(format!("{k} is not a number"))? * spec.scale;
            let g: f64 = c.and_then(num).ok_or(format!("the clone {k} is not a number"))?;
            if (g - w).abs() > w.abs() * 1e-4 + 1e-5 {
                return Err(format!("{k} is {g}, want {w}"));
            }
        }
        Ok(())
    }

    fn staged_files(rf: &mut Romfs, rst: &mut Rst, kind: &str) -> Res<Map<String, Vec<u8>>> {
        if !kind.starts_with("Enemy_C_") {
            return Ok(Map::new());
        }
        let m: Made = staged(rf, rst, kind)?;
        pk::sized(rf, rst, &m)?;
        Ok(m.outs.into_iter().map(|o| (o.path, o.z)).collect())
    }

    fn base_pack(rf: &mut Romfs, files: &Map<String, Vec<u8>>, kind: &str) -> Vec<Entry> {
        let bz: Vec<u8> = files.get(&pk::pack_of(kind)).cloned().unwrap_or_else(|| rf.read(&pk::pack_of(kind)).unwrap());
        sarc::parse(&rf.zs.decompress(&bz).unwrap()).unwrap()
    }

    fn packed(rf: &mut Romfs, m: &Made, rst: &Rst, base: &[Entry], kind: &str, spec: &SizeSpec) -> Result<(), String> {
        let path: String = pk::pack_of(&spec.actor);
        let o: &crate::staging::Out = m.outs.iter().find(|o| o.path == path).ok_or("no pack out")?;
        let es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&o.z).map_err(s)?).map_err(s)?;
        check(base, &es, kind, spec)?;
        for e in added(base, &es) {
            let got: u32 = m.sizes.iter().find(|x| x.0 == e.name).map(|x| x.1).ok_or(format!("{} has no size entry", e.name))?;
            let up: Option<String> = Byml::parse(&e.data).ok().and_then(|y| y.root.get("$parent").and_then(Node::as_str).and_then(unwork));
            let parent: u32 = match up {
                Some(p) => rst.get(&p).or_else(|| m.sizes.iter().find(|x| x.0 == p).map(|x| x.1)).ok_or(format!("the parent {p} has no size entry"))?,
                None => 0,
            };
            if (got as usize) < e.data.len() + parent as usize {
                return Err(format!("{} is sized {got}, below {} + {parent}", e.name, e.data.len()));
            }
        }
        if !m.sizes.iter().any(|x| x.0 == path) {
            return Err("the pack has no size entry".to_string());
        }
        for e in es.iter().filter(|e| e.name.ends_with(".ainb")) {
            let a: Ainb = Ainb::parse(&e.data).map_err(|x| format!("{}: {x}", e.name))?;
            let bad: Vec<String> = crate::ainb::audit(&a);
            if !bad.is_empty() {
                return Err(format!("{} audit: {}", e.name, bad.join(", ")));
            }
        }
        Ok(())
    }

    #[test]
    #[ignore]
    fn survey() {
        let Some(root) = std::env::var_os("OOTRR_ROMFS").map(std::path::PathBuf::from).filter(|p| p.is_dir()) else {
            eprintln!("skipped, no RomFS dump (set OOTRR_ROMFS)");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut rst: Rst = rsizetable::load(&mut rf).unwrap();
        let t: &SizeTable = table().unwrap();
        let kinds: J = js::parse(KINDS).unwrap();
        let placeable: Vec<String> = kinds.as_obj().unwrap().iter().filter(|(_, v)| ["can_be_randomly_placed", "can_be_hand_placed"].iter().any(|f| v.get(f).and_then(J::as_bool) == Some(true))).map(|(k, _)| k.clone()).collect();
        let all: Vec<String> = t.kinds.keys().cloned().collect();
        for k in &placeable {
            assert!(all.contains(k), "{k} is placeable but has no size row");
        }
        let (mut good_kinds, mut tried, mut good): (usize, usize, usize) = (0, 0, 0);
        let mut rejects: Vec<String> = Vec::new();
        for kind in &all {
            let files: Map<String, Vec<u8>> = match staged_files(&mut rf, &mut rst, kind) {
                Ok(f) => f,
                Err(e) => {
                    rejects.push(format!("{kind}: staging failed: {e}"));
                    continue;
                }
            };
            let have = |p: &str| files.get(p).cloned();
            let base: Vec<Entry> = base_pack(&mut rf, &files, kind);
            let mut ok: Vec<&SizeSpec> = Vec::new();
            let before: usize = rejects.len();
            for tier in t.tiers(kind).into_iter().filter(|x| *x != Tier::M) {
                let spec: &SizeSpec = t.spec(kind, tier).unwrap();
                tried += 1;
                match clone_pack_entries(&base, kind, spec, GlobalScale::default()).map_err(s).and_then(|es| check(&base, &es, kind, spec)) {
                    Ok(()) => ok.push(spec),
                    Err(e) => rejects.push(format!("{kind} {}: {e}", tier.key())),
                }
            }
            if !ok.is_empty() {
                let reqs: Vec<(&str, &SizeSpec)> = ok.iter().map(|x| (kind.as_str(), *x)).collect();
                match build_clones(&mut rf, &have, &rst, &reqs, GlobalScale::default()) {
                    Ok(m) => {
                        for x in &ok {
                            match packed(&mut rf, &m, &rst, &base, kind, x) {
                                Ok(()) => good += 1,
                                Err(e) => rejects.push(format!("{} packed: {e}", x.actor)),
                            }
                        }
                    }
                    Err(e) => rejects.push(format!("{kind}: build_clones failed: {e}")),
                }
            }
            if rejects.len() == before {
                good_kinds += 1;
            }
        }
        println!("survey: {good_kinds}/{} kinds clean, {good}/{tried} clones passed", all.len());
        for r in &rejects {
            println!("REJECT {r}");
        }
        assert!(rejects.is_empty(), "{} rejects", rejects.len());
    }

    const WATCH: &str = "Component/ActorPositionCalculatorParam/Enemy_A.game__component__ActorPositionCalculatorParam.bgyml";
    const WATCH_UP: &str = "Component/ActorPositionCalculatorParam/Enemy_B.game__component__ActorPositionCalculatorParam.bgyml";

    fn watched(own: Vec<(String, Node)>, up: Vec<(String, Node)>) -> Vec<Entry> {
        let mut es: Vec<Entry> = pack("Capsule", 18);
        let mut a: Byml = parse(&es[0]).unwrap();
        a.root.get_mut("Components").unwrap().set(ATTENTION_KEY, Node::Str(format!("?{WATCH}")));
        es[0].data = a.write().unwrap();
        let mut body: Vec<(String, Node)> = vec![k("$parent", Node::Str(work(WATCH_UP)))];
        body.extend(own);
        es.push(Entry { name: WATCH.to_string(), data: bytes(Node::Map(body)) });
        es.push(Entry { name: WATCH_UP.to_string(), data: bytes(Node::Map(up)) });
        es
    }

    #[test]
    fn feat_attention_scales_y_offsets() {
        let own: Vec<(String, Node)> = vec![k("CursorYOffset", Node::F32(-0.8)), k("NaviPosBone", Node::Str("Head".to_string())), k("NaviPosOffset", xyz(0.1, 0.2, 0.3))];
        let base: Vec<Entry> = watched(own, vec![k("CursorYOffset", Node::F32(9.0)), k("NaviPosYOffset", Node::F32(0.75))]);
        let zero: Vec<Entry> = watched(vec![k("NaviPosYOffset", Node::F32(0.0)), k("NextAttentionPosYOffset", Node::F32(1.5))], vec![k("NaviPosYOffset", Node::F32(2.0))]);
        let idle: Vec<Entry> = watched(vec![k("NaviPosYOffset", Node::F32(0.0))], Vec::new());
        let to: String = format!("Component/ActorPositionCalculatorParam/{CLASS}.game__component__ActorPositionCalculatorParam.bgyml");
        for (scale, cursor, navi, next) in [(0.4, -0.32, 0.3, 0.6), (2.5, -2.0, 1.875, 3.75)] {
            let out: Vec<Entry> = clone_pack_entries(&base, KIND, &spec(scale, 1.0), GlobalScale::default()).unwrap();
            assert_eq!(&out[..base.len()], &base[..]);
            assert_eq!(reference(&out, ATTENTION_KEY), Some(format!("?{to}")));
            let y: Byml = read(&out, &to);
            near(y.root.get("CursorYOffset"), cursor);
            near(y.root.get("NaviPosYOffset"), navi);
            assert_eq!(y.root.get("NextAttentionPosYOffset"), None);
            assert_eq!(y.root.get("NaviPosBone").and_then(Node::as_str), Some("Head"));
            assert_eq!(y.root.get("NaviPosOffset"), Some(&xyz(0.1, 0.2, 0.3)));
            assert_eq!(y.root.get("$parent").and_then(Node::as_str), Some(work(WATCH_UP).as_str()));
            let z: Byml = read(&clone_pack_entries(&zero, KIND, &spec(scale, 1.0), GlobalScale::default()).unwrap(), &to);
            near(z.root.get("NaviPosYOffset"), 0.0);
            near(z.root.get("NextAttentionPosYOffset"), next);
            let i: Vec<Entry> = clone_pack_entries(&idle, KIND, &spec(scale, 1.0), GlobalScale::default()).unwrap();
            assert_eq!(reference(&i, ATTENTION_KEY), None);
        }
    }

    const WATCHED: [(&str, &str, f64, f32); 12] = [
        ("Enemy_C_KnuckleBlack", "NaviPosYOffset", 2.5, 1.875),
        ("Enemy_C_KnuckleSilver", "NaviPosYOffset", 2.5, 1.875),
        ("Enemy_C_KnuckleWhite", "NextAttentionPosYOffset", 2.5, 1.875),
        ("Enemy_C_LeeverGiant", "NaviPosYOffset", 2.5, 4.375),
        ("Enemy_Dekubaba_Withered", "NaviPosYOffset", 2.034, 1.6272),
        ("Enemy_Guay", "NaviPosYOffset", 5.0, 3.75),
        ("Enemy_Octorok", "CursorYOffset", 2.414, -1.9312),
        ("Enemy_Octorok", "NaviPosYOffset", 2.414, 3.621),
        ("Enemy_Stalfos", "NaviPosYOffset", 2.011, 3.31815),
        ("Enemy_Stalfos", "NextAttentionPosYOffset", 2.011, 3.51925),
        ("Enemy_Stalfos_Weak", "NaviPosYOffset", 1.647, 2.3058),
        ("Enemy_Stalfos_Weak", "NextAttentionPosYOffset", 1.647, 2.4705),
    ];

    fn attention_part(part: usize) {
        let Some(root) = ootrr_game::test_romfs::env_os().map(std::path::PathBuf::from).filter(|p| p.is_dir()) else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut rst: Rst = rsizetable::load(&mut rf).unwrap();
        let t: &SizeTable = table().unwrap();
        let (mut n, mut pins): (usize, usize) = (0, 0);
        for kind in t.kinds.keys().skip(part).step_by(4) {
            let files: Map<String, Vec<u8>> = staged_files(&mut rf, &mut rst, kind).unwrap();
            let base: Vec<Entry> = base_pack(&mut rf, &files, kind);
            for tier in t.tiers(kind).into_iter().filter(|x| *x != Tier::M) {
                let spec: &SizeSpec = t.spec(kind, tier).unwrap();
                let es: Vec<Entry> = clone_pack_entries(&base, kind, spec, GlobalScale::default()).unwrap();
                assert_eq!(&es[..base.len()], &base[..], "{kind}");
                attention_kept(&base, &es, kind, spec).unwrap_or_else(|e| panic!("{}: {e}", spec.actor));
                n += 1;
                if tier != Tier::Xl {
                    continue;
                }
                let ys: Vec<Byml> = attention_at(&es, &pk::actor_file(&spec.actor)).unwrap();
                for (_, key, scale, want) in WATCHED.iter().filter(|w| w.0 == kind.as_str()) {
                    assert_eq!(spec.scale, *scale, "{kind}");
                    near(find(&ys, &[key]), *want);
                    pins += 1;
                }
                if kind.starts_with("Enemy_C_Knuckle") {
                    assert_eq!(find(&ys, &["CursorYOffset"]), None);
                    near(find(&ys, &["CursorNoticeIconBasePosOffset", "Y"]), 1.75);
                }
            }
        }
        let names: Vec<&String> = t.kinds.keys().skip(part).step_by(4).collect();
        assert_eq!(pins, WATCHED.iter().filter(|w| names.iter().any(|k| k.as_str() == w.0)).count());
        println!("attention: part {part}, {n} clones, {pins} pinned values");
        assert!(n > 0);
    }

    parts!(
        attention_part,
        feat_romfs_attention_y_offsets_part_1 = 0,
        feat_romfs_attention_y_offsets_part_2 = 1,
        feat_romfs_attention_y_offsets_part_3 = 2,
        feat_romfs_attention_y_offsets_part_4 = 3,
    );

    #[test]
    fn clone_file_names_swap_only_the_stem() {
        assert_eq!(file_for(INTERVAL, CLASS).unwrap(), "GameBalance/AttackInterval/Enemy_C_XL_A.game__gamebalance__AttackInterval.bgyml");
        assert!(file_for("NoFolder.bgyml", CLASS).is_err());
        assert!(file_for("Dir/NoExt", CLASS).is_err());
    }

    #[test]
    fn feat_dodongo_fire_scales_with_size_and_skips_atk_bullet_double_scale() {
        let Some(root) = std::env::var_os("OOTRR_ROMFS").map(std::path::PathBuf::from).filter(|p| p.is_dir()) else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut rst: Rst = rsizetable::load(&mut rf).unwrap();
        let made: Made = ce::dodongo::stage(&mut rf, &|_| None, &rst).unwrap();
        pk::sized(&mut rf, &mut rst, &made).unwrap();
        let dz: Vec<u8> = made.outs.iter().find(|o| o.path == pk::pack_of(ce::dodongo::CLASS)).unwrap().z.clone();
        let base: Vec<Entry> = sarc::parse(&rf.zs.decompress(&dz).unwrap()).unwrap();
        let t: &SizeTable = table().unwrap();
        let xl: &SizeSpec = t.spec(ce::dodongo::CLASS, Tier::Xl).unwrap();
        let es: Vec<Entry> = clone_pack_entries(&base, ce::dodongo::CLASS, xl, GlobalScale::default()).unwrap();
        let dp_path: String = format!("GameParameter/DodongoParam/{}.game__enemy__DodongoParam.bgyml", xl.actor);
        let dp: Byml = Byml::parse(&entry(&es, &dp_path).unwrap().data).unwrap();
        near(dp.root.get("FireMaxLength"), (4.5 * xl.scale) as f32);
        near(dp.root.get("FireMaxWidth"), (0.85 * xl.scale) as f32);
        near(dp.root.get("FireMinWidth"), (0.5 * xl.scale) as f32);
        near(dp.root.get("FireAtkMaxYScale"), (0.4 * xl.scale) as f32);
        near(dp.root.get("FireAttackRange"), (3.0 * xl.scale) as f32);
        near(dp.root.get("FireWallCheckRadius"), (0.15 * xl.scale) as f32);
        let sf_path: String = format!("Game/FittingModelToSlopeParam/{}.game__component__FittingModelToSlopeParam.bgyml", xl.actor);
        let sf: Byml = Byml::parse(&entry(&es, &sf_path).unwrap().data).unwrap();
        near(sf.root.get("RayCastLength"), (ce::dodongo::RAY_LEN as f64 * xl.scale) as f32);
        near(sf.root.get("RayCastStartPosYOffset"), (ce::dodongo::RAY_Y_OFFSET as f64 * xl.scale) as f32);
        let set: Byml = Byml::parse(&entry(&es, &set_file(&xl.actor)).unwrap().data).unwrap();
        let bullet: &Node = set.root.get("ShapeNamePathAry").and_then(Node::as_arr).unwrap().iter().find(|n| n.get("Name").and_then(Node::as_str) == Some("Atk_Bullet")).unwrap();
        assert_eq!(bullet.get("FilePath").and_then(Node::as_str), Some("Work/Phive/ShapeParam/Enemy_Dodongo_Atk_Bullet.phive__ShapeParam.gyml"));
        let basic_path: String = format!("AI/{}.action.basicattack.module.ainb", xl.actor);
        let basic: Ainb = Ainb::parse(&entry(&es, &basic_path).unwrap().data).unwrap();
        assert!(crate::ainb::audit(&basic).is_empty());
        let prep: usize = basic.find_els("ExecuteShooterPrepare")[0];
        let pg: usize = basic.find_in(prep, 2, "PrepareScale").unwrap();
        let px: Input = basic.input(2, pg).unwrap();
        let ps: f32 = f32::from_le_bytes([px.val[0], px.val[1], px.val[2], px.val[3]]);
        assert!((ps - xl.scale as f32).abs() < 1e-4, "{ps}");
        let mtx: usize = basic.find_els("OneShotXLinkSetMtx")[0];
        let mg: usize = basic.find_in(mtx, 4, "Scale").unwrap();
        let mx: Input = basic.input(4, mg).unwrap();
        let ms: f32 = f32::from_le_bytes([mx.val[0], mx.val[1], mx.val[2], mx.val[3]]);
        assert!((ms - xl.scale as f32).abs() < 1e-4, "{ms}");
    }

    #[test]
    fn feat_likelike_slope_and_cct_bevel_scale_with_size() {
        let Some(root) = std::env::var_os("OOTRR_ROMFS").map(std::path::PathBuf::from).filter(|p| p.is_dir()) else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut rst: Rst = rsizetable::load(&mut rf).unwrap();
        let raw: &str = include_str!("../../../../data/behaviors/Enemy_LikeLike.json");
        let rec: crate::fight::recipe::Recipe = crate::fight::recipe::parse(raw).unwrap();
        let (made, notes): (Made, Vec<crate::fight::apply::Note>) = crate::fight::apply::stage(&mut rf, &|_| None, &rst, &rec).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        pk::sized(&mut rf, &mut rst, &made).unwrap();
        let dz: Vec<u8> = made.outs.iter().find(|o| o.path == pk::pack_of("Enemy_LikeLike")).unwrap().z.clone();
        let base: Vec<Entry> = sarc::parse(&rf.zs.decompress(&dz).unwrap()).unwrap();
        let t: &SizeTable = table().unwrap();
        for tier in [Tier::Xs, Tier::Xl] {
            let sp: &SizeSpec = t.spec("Enemy_LikeLike", tier).unwrap();
            let es: Vec<Entry> = clone_pack_entries(&base, "Enemy_LikeLike", sp, GlobalScale::default()).unwrap();
            let sf_path: String = format!("Game/FittingModelToSlopeParam/{}.game__component__FittingModelToSlopeParam.bgyml", sp.actor);
            let sf: Byml = Byml::parse(&entry(&es, &sf_path).unwrap().data).unwrap();
            near(sf.root.get("RayCastLength"), (2.5 * sp.scale) as f32);
            near(sf.root.get("RayCastStartPosYOffset"), (1.0 * sp.scale) as f32);
            assert_eq!(sf.root.get("FittingMethod"), Some(&Node::U32(1_258_993_814)));
            assert_eq!(sf.root.get("FrontLeftBoneName").and_then(Node::as_str), Some("Leg_O_2"));
            assert_eq!(sf.root.get("FrontRightBoneName").and_then(Node::as_str), Some("Leg_C_2"));
            assert_eq!(sf.root.get("BackLeftBoneName").and_then(Node::as_str), Some("Leg_K_2"));
            assert_eq!(sf.root.get("BackRightBoneName").and_then(Node::as_str), Some("Leg_G_2"));
            let set: Byml = Byml::parse(&entry(&es, &set_file(&sp.actor)).unwrap().data).unwrap();
            let st: &Node = set
                .root
                .get("ShapeNamePathAry")
                .and_then(Node::as_arr)
                .unwrap()
                .iter()
                .find(|n| n.get("Name").and_then(Node::as_str) == Some("Standing"))
                .unwrap();
            let shape_path: String = unwork(st.get("FilePath").and_then(Node::as_str).unwrap()).unwrap();
            let shy: Byml = Byml::parse(&entry(&es, &shape_path).unwrap().data).unwrap();
            let prism: &Node = &shy.root.get("Prism").and_then(Node::as_arr).unwrap()[0];
            near(prism.get("HeightStep"), (0.85 * sp.scale) as f32);
            near(prism.get("Radius"), (1.35 * sp.scale) as f32);
        }
    }
}
