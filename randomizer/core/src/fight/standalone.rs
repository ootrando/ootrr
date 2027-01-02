use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::fs;
use std::path::{Path as P, PathBuf as PB};

use crate::chest_slot::LIST;
use crate::custom_enemies::{self as ce, pack as pk, Write};
use crate::difficulty::enhance_enemies as ee;
use crate::error::{Error as E, Res};
use crate::fight::apply::{self as fa, StageRecord};
use crate::fight::cards::Cards;
use crate::fight::extra::{load_dir, record_skip, GroupedOverlays, LoadedExtra, SkippedEntry};
use crate::fight::manifest::{
    builder_version, catalogue_sha256, check_not_seed_dir, compute_built_files_sha256, projectile_sync,
    Manifest, ManifestActor, ManifestFlag, ManifestProjectile, FOUNDATION_VERSION, STANDALONE_DETAILS,
};
use crate::fight::recipe::{Layers, Recipe};
use crate::mod_out::{mod_id, MOD_TOML};
use crate::modpack::{Host, Pack};
use crate::qol::edit_zs;
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst};
use crate::staging::Out;
use crate::TITLE_ID;

#[derive(Clone, Debug)]
pub struct BuildEnemiesOpts {
    pub enhanced: bool,
    pub extra_behaviors: Option<PB>,
    pub strict_behaviors: bool,
    pub actors: Vec<String>,
    pub only: Vec<String>,
    pub rstb_pad_kb: u32,
    pub host: Host,
}

impl Default for BuildEnemiesOpts {
    fn default() -> BuildEnemiesOpts {
        BuildEnemiesOpts {
            enhanced: false,
            extra_behaviors: None,
            strict_behaviors: false,
            actors: Vec::new(),
            only: Vec::new(),
            rstb_pad_kb: 0,
            host: Host::Eden,
        }
    }
}

#[derive(Clone, Debug)]
pub struct BuiltEnemies {
    pub root: PB,
    pub manifest: Manifest,
    pub warnings: Vec<String>,
}

pub fn record_stage_records(
    recs: Vec<StageRecord>,
    layer_names: &[String],
    actors: &mut BM<String, ManifestActor>,
    projectiles: &mut Vec<ManifestProjectile>,
    gamedata_flags: &mut BM<String, i32>,
) {
    for rec in recs {
        for (proj, donor) in rec.projectiles {
            let sync: String = projectile_sync(donor.as_deref(), &proj).to_string();
            if !projectiles.iter().any(|p| p.actor == proj && p.maker == rec.enemy) {
                projectiles.push(ManifestProjectile {
                    actor: proj,
                    maker: rec.enemy.clone(),
                    sync,
                });
            }
        }
        for (name, def_val) in rec.gamedata_flags {
            gamedata_flags.entry(name).or_insert(def_val);
        }
        actors.insert(
            rec.enemy,
            ManifestActor {
                base: rec.base,
                in_place: rec.in_place,
                layers: layer_names.to_vec(),
            },
        );
    }
}

fn has_extra_base(layers: &Layers, base: &str) -> bool {
    layers.overlay_files.contains_key(base)
        || layers.bases.get(base) != Layers::enhanced(layers.enhanced).bases.get(base)
}

#[allow(clippy::too_many_arguments)]
pub fn write_clone_with_fallback<T>(
    enemy: &str,
    base: &str,
    layers: &Layers,
    strict: bool,
    skipped: &mut Vec<SkippedEntry>,
    warnings: &mut Vec<String>,
    mut f: impl FnMut(&Layers) -> Res<T>,
) -> Res<(T, Vec<String>)> {
    let has_clone: bool = layers.overlays.contains_key(enemy);
    let has_base: bool = has_extra_base(layers, base);
    match f(layers) {
        Ok(v) => Ok((v, active_layers(layers.enhanced, layers.multiplayer && (has_clone || has_base)))),
        Err(e) => {
            if strict || !layers.multiplayer || (!has_clone && !has_base) {
                return Err(e);
            }
            let clone_file: &str = layers.overlay_files.get(enemy).map(String::as_str).unwrap_or(enemy);
            let base_file: &str = layers.overlay_files.get(base).map(String::as_str).unwrap_or(base);
            if has_clone {
                let no_clone: Layers = layers.without_clone_overlay(enemy);
                match f(&no_clone) {
                    Ok(v) => {
                        record_skip(false, skipped, warnings, clone_file, enemy, e.to_string())?;
                        return Ok((v, active_layers(layers.enhanced, has_base)));
                    }
                    Err(e2) => {
                        if !has_base {
                            return Err(e2);
                        }
                        let clean: Layers = no_clone.without_overlay(enemy, base);
                        let v: T = f(&clean)?;
                        record_skip(false, skipped, warnings, clone_file, enemy, e.to_string())?;
                        record_skip(false, skipped, warnings, base_file, enemy, e2.to_string())?;
                        return Ok((v, active_layers(layers.enhanced, false)));
                    }
                }
            }
            let clean: Layers = layers.without_overlay(enemy, base);
            let v: T = f(&clean)?;
            record_skip(false, skipped, warnings, base_file, enemy, e.to_string())?;
            Ok((v, active_layers(layers.enhanced, false)))
        }
    }
}

pub fn active_layers(enhanced: bool, multiplayer: bool) -> Vec<String> {
    let mut out: Vec<String> = vec!["changes".to_string()];
    if enhanced {
        out.push("enhanced".to_string());
    }
    if multiplayer {
        out.push("multiplayer".to_string());
    }
    out
}

pub fn write_gamedata_flags(
    rf: &mut Romfs,
    pk: &Pack,
    rst: &mut Option<Rst>,
    flags: &BM<String, i32>,
) -> Res<usize> {
    if flags.is_empty() {
        return Ok(0);
    }
    let work: PB = pk.work.join("romfs");
    let pairs: Vec<(&str, i32)> = flags.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    let out: Out = crate::staging::with_staged(&work, |have| {
        edit_zs(rf, have, LIST, |raw| ee::ensure_int_flags(raw, &pairs, "extra behaviors"))
    })?;
    pk.write_romfs(&out.path, &out.z)?;
    if out.new > out.old {
        if rst.is_none() {
            *rst = Some(rsizetable::load(rf)?);
        }
        if let Some(t) = rst.as_mut() {
            let _: usize = crate::staging::grow_out(rf, t, &out)?;
        }
    }
    Ok(1)
}

#[allow(clippy::too_many_arguments)]
pub fn apply_extra_in_place(
    rf: &mut Romfs,
    pk: &Pack,
    rst: &mut Option<Rst>,
    loaded: &LoadedExtra,
    refused_enemies: &BS<String>,
    enhanced: bool,
    strict: bool,
    actors: &mut BM<String, ManifestActor>,
    projectiles: &mut Vec<ManifestProjectile>,
    gamedata_flags: &mut BM<String, i32>,
    skipped: &mut Vec<SkippedEntry>,
    warnings: &mut Vec<String>,
) -> Res<usize> {
    apply_extra_in_place_filtered(
        rf,
        pk,
        rst,
        loaded,
        refused_enemies,
        enhanced,
        strict,
        None,
        actors,
        projectiles,
        gamedata_flags,
        skipped,
        warnings,
    )
}

#[allow(clippy::too_many_arguments)]
fn apply_extra_in_place_filtered(
    rf: &mut Romfs,
    pk: &Pack,
    rst: &mut Option<Rst>,
    loaded: &LoadedExtra,
    refused_enemies: &BS<String>,
    enhanced: bool,
    strict: bool,
    only: Option<&BS<String>>,
    actors: &mut BM<String, ManifestActor>,
    projectiles: &mut Vec<ManifestProjectile>,
    gamedata_flags: &mut BM<String, i32>,
    skipped: &mut Vec<SkippedEntry>,
    warnings: &mut Vec<String>,
) -> Res<usize> {
    let grouped: GroupedOverlays = loaded.group_overlays();
    let shipped_map: BM<String, Recipe> = ce::shipped_in_place()?
        .into_iter()
        .map(|r| (r.enemy.clone(), r))
        .collect();
    let mut written: usize = 0;
    for (enemy, (files, recipe)) in grouped.in_place {
        if refused_enemies.contains(&enemy) || only.is_some_and(|set| !set.contains(&enemy)) {
            continue;
        }
        let label: String = files.join(", ");
        if !rf.has(&pk::pack_of(&recipe.base))? {
            record_skip(strict, skipped, warnings, &label, &enemy, format!("unknown enemy {}", recipe.base))?;
            continue;
        }
        let combined: Recipe = match shipped_map.get(&enemy) {
            Some(base_r) => match crate::fight::extra::merge_recipe(base_r, &recipe) {
                Ok(c) => c,
                Err(e) => {
                    record_skip(strict, skipped, warnings, &label, &enemy, e.to_string())?;
                    continue;
                }
            },
            None => recipe,
        };
        let mut resolved: Recipe = match combined.resolve_layers(None, enhanced, true, &[]) {
            Ok(r) => r,
            Err(e) => {
                record_skip(strict, skipped, warnings, &label, &enemy, e.to_string())?;
                continue;
            }
        };
        ensure_friendly_fire(rf, &mut resolved);
        let mut recs: Vec<StageRecord> = Vec::new();
        let cards_ref: &Cards = &loaded.cards;
        let res: Res<usize> = pk::write_staged(rf, pk, rst, "extra behaviors: no size table", |rf, have, t| {
            let (m, _notes, r): (pk::Made, Vec<fa::Note>, Vec<StageRecord>) =
                fa::stage_many_with_cards(rf, have, t, &[&resolved], Some(cards_ref))
                    .map_err(|f| E::Msg(f.to_string()))?;
            recs = r;
            Ok(m)
        });
        match res {
            Ok(n) => {
                written += n;
                let layers: Vec<String> = active_layers(enhanced, true);
                for rec in recs {
                    for (proj, donor) in rec.projectiles {
                        let sync: String = projectile_sync(donor.as_deref(), &proj).to_string();
                        projectiles.push(ManifestProjectile {
                            actor: proj,
                            maker: rec.enemy.clone(),
                            sync,
                        });
                    }
                    for (name, def_val) in rec.gamedata_flags {
                        gamedata_flags.entry(name).or_insert(def_val);
                    }
                    actors.insert(
                        rec.enemy,
                        ManifestActor {
                            base: rec.base,
                            in_place: rec.in_place,
                            layers: layers.clone(),
                        },
                    );
                }
            }
            Err(e) => {
                record_skip(strict, skipped, warnings, &label, &enemy, e.to_string())?;
            }
        }
    }
    Ok(written)
}

#[allow(clippy::too_many_arguments)]
fn is_default_friendly_fire_target(k: &crate::enemy_rando::data::Kind) -> bool {
    if k.source != crate::enemy_rando::data::Source::Vanilla {
        return false;
    }
    if k.kind_type == crate::enemy_rando::data::KindType::Boss || k.id.starts_with("Enemy_DungeonBoss_") {
        return false;
    }
    if k.id.contains("_Dictionary")
        || k.id.ends_with("_Haribote")
        || k.id.ends_with("_Dummy")
        || k.id.ends_with("_EffectLocater")
        || k.id.ends_with("_ClimaxOnly")
        || k.id.ends_with("_Leaf")
    {
        return false;
    }
    !k.soul_exempt_reason
        .as_deref()
        .is_some_and(|r| r.contains("not an enemy") || r.contains("out of scope"))
}

pub(crate) fn friendly_fire_op() -> crate::fight::recipe::Change {
    crate::fight::recipe::Change::Behavior {
        id: "can_hurt_other_enemies".to_string(),
        card: "can_hurt_other_enemies".to_string(),
        values: vec![
            ("enabled".to_string(), crate::json::Json::Bool(true)),
            ("protect_self".to_string(), crate::json::Json::Bool(true)),
        ],
    }
}

pub(crate) fn has_friendly_fire_op(changes: &[crate::fight::recipe::Change]) -> bool {
    changes.iter().any(|c| matches!(c, crate::fight::recipe::Change::Behavior { card, .. } if card == "can_hurt_other_enemies"))
}

pub(crate) fn base_opted_out_friendly_fire(r: &Recipe) -> bool {
    if !r.inherit_base_layers || r.enemy == r.base {
        return false;
    }
    let Ok(shipped) = ce::shipped_in_place() else {
        return false;
    };
    let Some(base) = shipped.iter().find(|b| b.enemy == r.base) else {
        return false;
    };
    base.changes.iter().any(|c| {
        matches!(
            c,
            crate::fight::recipe::Change::Behavior { card, values, .. }
                if card == "can_hurt_other_enemies"
                    && values.iter().any(|(k, v)| k == "enabled" && *v == crate::json::Json::Bool(false))
        )
    })
}

pub(crate) fn ensure_friendly_fire(rf: &mut Romfs, r: &mut Recipe) {
    let is_boss: bool = r.enemy.starts_with("Enemy_DungeonBoss_") || r.base.starts_with("Enemy_DungeonBoss_");
    if r.format >= crate::fight::recipe::FORMAT_V2
        && !is_boss
        && !has_friendly_fire_op(&r.changes)
        && !base_opted_out_friendly_fire(r)
        && pack_supports_friendly_fire(rf, &r.base)
    {
        r.changes.push(friendly_fire_op());
    }
}

fn pack_supports_friendly_fire(rf: &mut Romfs, enemy: &str) -> bool {
    let path: String = pk::pack_of(enemy);
    let Ok(raw) = rf.read_zs(&path) else {
        return false;
    };
    let Ok(es) = crate::sarc::parse(&raw) else {
        return false;
    };
    crate::fight::apply::behaviors::can_apply_friendly_fire(&es, enemy)
}

pub fn apply_shipped_in_place(
    rf: &mut Romfs,
    pk: &Pack,
    rst: &mut Option<Rst>,
    enhanced: bool,
    actors: &mut BM<String, ManifestActor>,
    projectiles: &mut Vec<ManifestProjectile>,
    gamedata_flags: &mut BM<String, i32>,
) -> Res<usize> {
    apply_shipped_in_place_filtered(rf, pk, rst, enhanced, None, actors, projectiles, gamedata_flags)
}

#[allow(clippy::too_many_arguments)]
fn apply_shipped_in_place_filtered(
    rf: &mut Romfs,
    pk: &Pack,
    rst: &mut Option<Rst>,
    enhanced: bool,
    only: Option<&BS<String>>,
    actors: &mut BM<String, ManifestActor>,
    projectiles: &mut Vec<ManifestProjectile>,
    gamedata_flags: &mut BM<String, i32>,
) -> Res<usize> {
    let shipped: Vec<Recipe> = ce::shipped_in_place()?;
    let mut written: usize = 0;
    for recipe in shipped {
        if actors.contains_key(&recipe.enemy) || only.is_some_and(|set| !set.contains(&recipe.enemy)) {
            continue;
        }
        let mut resolved: Recipe = recipe.resolve_layers(None, enhanced, false, &[]).map_err(|e| E::Msg(e.to_string()))?;
        ensure_friendly_fire(rf, &mut resolved);
        if resolved.changes.is_empty() {
            continue;
        }
        let mut recs: Vec<StageRecord> = Vec::new();
        written += pk::write_staged(rf, pk, rst, "enhanced enemies: no size table", |rf, have, t| {
            let (m, _notes, r): (pk::Made, Vec<fa::Note>, Vec<StageRecord>) =
                fa::stage_many_with_cards(rf, have, t, &[&resolved], None)
                    .map_err(|f| E::Msg(f.to_string()))?;
            recs = r;
            Ok(m)
        })?;
        let layers: Vec<String> = active_layers(enhanced && !recipe.enhanced.is_empty(), false);
        record_stage_records(recs, &layers, actors, projectiles, gamedata_flags);
    }
    if let Ok(kd) = crate::enemy_rando::data::data() {
        let mut ids: Vec<&str> = kd.kinds.values().filter(|k| is_default_friendly_fire_target(k)).map(|k| k.id.as_str()).collect();
        ids.sort_unstable();
        for enemy in ids {
            if actors.contains_key(enemy) || only.is_some_and(|set| !set.contains(enemy)) || !pack_supports_friendly_fire(rf, enemy) {
                continue;
            }
            let r: Recipe = Recipe {
                format: crate::fight::recipe::FORMAT_V2,
                enemy: enemy.to_string(),
                base: enemy.to_string(),
                changes: vec![friendly_fire_op()],
                enhanced: Vec::new(),
                multiplayer: Vec::new(),
                inherit_base_layers: true,
                layout: None,
            };
            let mut recs: Vec<StageRecord> = Vec::new();
            let res: Res<usize> = pk::write_staged(rf, pk, rst, "friendly fire: no size table", |rf, have, t| {
                let (m, _notes, rec): (pk::Made, Vec<fa::Note>, Vec<StageRecord>) =
                    fa::stage_many_with_cards(rf, have, t, &[&r], None)
                        .map_err(|f| E::Msg(f.to_string()))?;
                recs = rec;
                Ok(m)
            });
            if let Ok(n) = res {
                written += n;
                let layers: Vec<String> = active_layers(false, false);
                record_stage_records(recs, &layers, actors, projectiles, gamedata_flags);
            }
        }
    }
    Ok(written)
}

fn pad_actor_rstb(
    rf: &mut Romfs,
    work_romfs: &P,
    t: &mut Rst,
    actors: &BM<String, ManifestActor>,
    pad_bytes: u32,
) -> Res<()> {
    for enemy in actors.keys() {
        let rel: String = pk::pack_of(enemy);
        if let Some(cur) = t.get(&rel) {
            t.set_size(&rel, cur.saturating_add(pad_bytes))?;
        }
        let staged: PB = work_romfs.join(&rel);
        if let Ok(z) = fs::read(&staged)
            && let Ok(raw) = rf.zs.decompress(&z)
            && let Ok(entries) = crate::sarc::parse(&raw)
        {
            for entry in entries {
                if (entry.name.ends_with(".ainb") || entry.name.ends_with(".bgyml"))
                    && let Some(cur) = t.get(&entry.name)
                {
                    t.set_size(&entry.name, cur.saturating_add(pad_bytes))?;
                }
            }
        }
    }
    Ok(())
}

pub fn sync_in_place_parents(
    rf: &mut Romfs,
    pk: &Pack,
    rst: &mut Option<Rst>,
    actors: &BM<String, ManifestActor>,
) -> Res<usize> {
    let parents: Vec<&str> = actors.iter().filter(|(_, m)| m.in_place).map(|(k, _)| k.as_str()).collect();
    if parents.is_empty() {
        return Ok(0);
    }
    let staged_root: PB = pk.work.join("romfs");
    let mut updates: BM<String, (Vec<u8>, Vec<crate::sarc::Entry>)> = BM::new();
    for parent in &parents {
        let pack_path: String = pk::pack_of(parent);
        let Some(st_z) = crate::staging::staged(&staged_root, &pack_path)? else {
            continue;
        };
        let van_raw: Vec<u8> = rf.read_zs(&pack_path)?;
        let van_es: Vec<crate::sarc::Entry> = crate::sarc::parse(&van_raw)?;
        let st_raw: Vec<u8> = rf.zs.decompress(&st_z)?;
        let st_es: Vec<crate::sarc::Entry> = crate::sarc::parse(&st_raw)?;
        let actor_path: String = pk::actor_file(parent);
        let Some(actor_entry) = st_es.iter().find(|e| e.name == actor_path) else {
            continue;
        };
        let companions: Vec<crate::sarc::Entry> = st_es
            .iter()
            .filter(|e| {
                e.name != actor_path
                    && match van_es.iter().find(|v| v.name == e.name) {
                        Some(v) => v.data != e.data,
                        None => true,
                    }
            })
            .cloned()
            .collect();
        updates.insert(actor_path, (actor_entry.data.clone(), companions));
    }
    if updates.is_empty() {
        return Ok(0);
    }
    let mut candidates: BS<String> = BS::new();
    for p in rf.list("Pack/Actor")? {
        if let Some(stem) = p.strip_prefix("Pack/Actor/").and_then(|s| s.strip_suffix(".pack.zs"))
            && stem.starts_with("Enemy_")
        {
            candidates.insert(stem.to_string());
        }
    }
    let staged_dir: PB = staged_root.join("Pack").join("Actor");
    if staged_dir.is_dir() {
        for ent in std::fs::read_dir(&staged_dir)? {
            let ent: std::fs::DirEntry = ent?;
            let fname: String = ent.file_name().to_string_lossy().into_owned();
            if let Some(stem) = fname.strip_suffix(".pack.zs") {
                candidates.insert(stem.to_string());
            }
        }
    }
    let mut targets: Vec<String> = Vec::new();
    for class in candidates {
        let own_actor: String = pk::actor_file(&class);
        let pack_path: String = pk::pack_of(&class);
        let raw: Vec<u8> = match crate::staging::staged(&staged_root, &pack_path)? {
            Some(z) => rf.zs.decompress(&z)?,
            None => rf.read_zs(&pack_path)?,
        };
        let es: Vec<crate::sarc::Entry> = crate::sarc::parse(&raw)?;
        let needs: bool = updates.iter().any(|(ap, (bytes, _))| {
            *ap != own_actor && es.iter().any(|e| e.name == *ap && e.data != *bytes)
        });
        if needs {
            targets.push(class);
        }
    }
    if targets.is_empty() {
        return Ok(0);
    }
    pk::write_staged(rf, pk, rst, "parent sync: no size table", |rf, have, t| {
        let mut m: pk::Made = pk::Made::default();
        let mut tbl: pk::Tables = pk::Tables::load(rf, have)?;
        for class in &targets {
            let own_actor: String = pk::actor_file(class);
            pk::stage_in_place_with_peers_heap(rf, have, t, &mut m, &mut tbl, class, &[], 0, |base, _| {
                let mut es: Vec<crate::sarc::Entry> = base.to_vec();
                for (ap, (bytes, companions)) in &updates {
                    if *ap == own_actor {
                        continue;
                    }
                    let Some(pos) = es.iter().position(|e| e.name == *ap) else {
                        continue;
                    };
                    if es[pos].data == *bytes {
                        continue;
                    }
                    es[pos].data = bytes.clone();
                    for c in companions {
                        if let Some(cp) = es.iter().position(|e| e.name == c.name) {
                            es[cp].data = c.data.clone();
                        } else {
                            es.push(c.clone());
                        }
                    }
                }
                Ok(es)
            })?;
        }
        tbl.outs(&mut m.outs)?;
        Ok(m)
    })
}

fn write_standalone_mod_toml(root: &P, name: &str) -> Res<PB> {
    let version: &str = env!("CARGO_PKG_VERSION");
    let details: String = format!("{STANDALONE_DETAILS}, built with OOTRR {version}.");
    let text: String = format!(
        "id = \"{}\"\nname = \"{}\"\nversion = \"{}\"\ndescription = \"{}\"\norder = \"last\"\n",
        mod_id(name),
        name.replace('"', ""),
        version.split(['-', '+']).next().unwrap_or(version),
        details.replace('"', "")
    );
    let at: PB = root.join(MOD_TOML);
    fs::write(&at, text)?;
    Ok(at)
}

pub fn build_enemies(romfs: &P, load: &P, mod_name: &str, opts: &BuildEnemiesOpts) -> Res<BuiltEnemies> {
    let root: PB = Pack::root_for(load, TITLE_ID, mod_name, opts.host)?;
    check_not_seed_dir(&root)?;
    crate::modpack::finish(&root, build_enemies_held(romfs, load, mod_name, opts))
}

fn build_enemies_held(romfs: &P, load: &P, mod_name: &str, opts: &BuildEnemiesOpts) -> Res<BuiltEnemies> {
    let mut rf: Romfs = Romfs::open(romfs)?;
    let loaded: Option<LoadedExtra> = match &opts.extra_behaviors {
        Some(dir) => Some(load_dir(dir, opts.strict_behaviors)?),
        None => None,
    };
    let mut skipped: Vec<SkippedEntry> = loaded.as_ref().map(|l| l.skipped.clone()).unwrap_or_default();
    let mut warnings: Vec<String> = loaded.as_ref().map(|l| l.warnings.clone()).unwrap_or_default();
    let extra_sha: Option<String> = loaded.as_ref().map(|l| l.extra_behaviors_sha256.clone());
    let (layers, refused_enemies): (Layers, BS<String>) = match &loaded {
        Some(l) => l.build_layers(opts.enhanced, opts.strict_behaviors, &mut skipped, &mut warnings)?,
        None => (Layers::enhanced(opts.enhanced), BS::new()),
    };
    let grouped: Option<GroupedOverlays> = loaded.as_ref().map(LoadedExtra::group_overlays);
    let pk: Pack = Pack::begin_for(load, TITLE_ID, mod_name, opts.host)?;
    let mut rst: Option<Rst> = Some(rsizetable::load(&mut rf)?);
    let mut actors: BM<String, ManifestActor> = BM::new();
    let mut projectiles: Vec<ManifestProjectile> = Vec::new();
    let mut gamedata_flags: BM<String, i32> = BM::new();
    let layer_names: Vec<String> = active_layers(opts.enhanced, loaded.is_some());

    for actor in &opts.actors {
        let handled_extra: bool = if let Some(ref g) = grouped
            && let Some((files, ov)) = g.clones.get(actor)
            && ce::base_of(actor).is_none()
        {
            if !refused_enemies.contains(actor) {
                let label: String = files.join(", ");
                if !rf.has(&pk::pack_of(&ov.base))? {
                    record_skip(opts.strict_behaviors, &mut skipped, &mut warnings, &label, actor, format!("unknown base {}", ov.base))?;
                } else {
                    match layers.without_clone_overlay(actor).resolve(ov) {
                        Err(e) => {
                            record_skip(opts.strict_behaviors, &mut skipped, &mut warnings, &label, actor, e.to_string())?;
                        }
                        Ok(resolved) => {
                            let cards_ref: Option<&Cards> = loaded.as_ref().map(|l| &l.cards);
                            let mut recs: Vec<StageRecord> = Vec::new();
                            let res: Res<usize> = pk::write_staged(&mut rf, &pk, &mut rst, "build-enemies: no size table", |rf, have, t| {
                                let (m, _notes, r): (pk::Made, Vec<fa::Note>, Vec<StageRecord>) =
                                    fa::stage_many_with_cards(rf, have, t, &[&resolved], cards_ref)
                                        .map_err(|f| E::Msg(f.to_string()))?;
                                recs = r;
                                Ok(m)
                            });
                            match res {
                                Ok(_) => {
                                    record_stage_records(recs, &layer_names, &mut actors, &mut projectiles, &mut gamedata_flags);
                                }
                                Err(e) => {
                                    record_skip(opts.strict_behaviors, &mut skipped, &mut warnings, &label, actor, e.to_string())?;
                                }
                            }
                        }
                    }
                }
            }
            true
        } else {
            false
        };
        if handled_extra {
            continue;
        }
        if let Some(fam) = ce::FAMILIES.iter().find(|f| (f.base_of)(actor).is_some()) {
            let base: &str = (fam.base_of)(actor).unwrap_or(actor.as_str());
            let ((_, recs), applied): ((usize, Vec<StageRecord>), Vec<String>) = write_clone_with_fallback(
                actor,
                base,
                &layers,
                opts.strict_behaviors,
                &mut skipped,
                &mut warnings,
                |l| match fam.write {
                    Write::Placed(w) => w(&mut rf, &pk, &mut rst, &[actor.as_str()], l),
                    Write::Encounter(w) => w(&mut rf, &pk, &mut rst, l),
                },
            )?;
            record_stage_records(recs, &applied, &mut actors, &mut projectiles, &mut gamedata_flags);
        } else if actor == ce::volvagia::CLASS {
            let ((_, _, recs), applied): ((usize, Vec<String>, Vec<StageRecord>), Vec<String>) = write_clone_with_fallback(
                ce::volvagia::CLASS,
                ce::volvagia::BASE,
                &layers,
                opts.strict_behaviors,
                &mut skipped,
                &mut warnings,
                |l| ce::volvagia::write_with(&mut rf, &pk, &mut rst, l),
            )?;
            record_stage_records(recs, &applied, &mut actors, &mut projectiles, &mut gamedata_flags);
        } else if actor == ce::likelike_storage::CLASS {
            let ((_, _, recs), applied): ((usize, Vec<String>, Vec<StageRecord>), Vec<String>) = write_clone_with_fallback(
                ce::likelike_storage::CLASS,
                ce::likelike_storage::BASE,
                &layers,
                opts.strict_behaviors,
                &mut skipped,
                &mut warnings,
                |l| ce::likelike_storage::write_with(&mut rf, &pk, &mut rst, l),
            )?;
            record_stage_records(recs, &applied, &mut actors, &mut projectiles, &mut gamedata_flags);
        } else if actor == ce::gohma_laser::CLASS {
            let ((_, recs), applied): ((usize, Vec<StageRecord>), Vec<String>) = write_clone_with_fallback(
                ce::gohma_laser::CLASS,
                ce::gohma_laser::BASE,
                &layers,
                opts.strict_behaviors,
                &mut skipped,
                &mut warnings,
                |l| ce::gohma_laser::write_with(&mut rf, &pk, &mut rst, l),
            )?;
            record_stage_records(recs, &applied, &mut actors, &mut projectiles, &mut gamedata_flags);
        } else {
            return Err(E::Msg(format!("build-enemies: unknown actor {actor}")));
        }
    }

    let only_set: Option<BS<String>> = if opts.only.is_empty() {
        None
    } else {
        Some(opts.only.iter().cloned().collect())
    };
    if let Some(ref extra) = loaded {
        let _: usize = apply_extra_in_place_filtered(
            &mut rf,
            &pk,
            &mut rst,
            extra,
            &refused_enemies,
            opts.enhanced,
            opts.strict_behaviors,
            only_set.as_ref(),
            &mut actors,
            &mut projectiles,
            &mut gamedata_flags,
            &mut skipped,
            &mut warnings,
        )?;
    }
    let _: usize = apply_shipped_in_place_filtered(
        &mut rf,
        &pk,
        &mut rst,
        opts.enhanced,
        only_set.as_ref(),
        &mut actors,
        &mut projectiles,
        &mut gamedata_flags,
    )?;
    let _: usize = ce::hookshot_shock::write(&mut rf, &pk, &mut rst, only_set.as_ref(), &mut actors)?;

    let _: usize = write_gamedata_flags(&mut rf, &pk, &mut rst, &gamedata_flags)?;

    let flag_list: Vec<ManifestFlag> = gamedata_flags
        .into_iter()
        .map(|(name, default)| ManifestFlag {
            name,
            kind: "Int".to_string(),
            default,
            save: false,
        })
        .collect();
    let work_romfs: PB = pk.work.join("romfs");
    let built_sha: String = compute_built_files_sha256(&mut rf, &work_romfs, &actors, &projectiles, &flag_list)?;

    if let Some(t) = &mut rst {
        if opts.rstb_pad_kb > 0 {
            let pad_bytes: u32 = opts.rstb_pad_kb.saturating_mul(1024);
            pad_actor_rstb(&mut rf, &work_romfs, t, &actors, pad_bytes)?;
        }
        if opts.host.one_table() {
            let _: rsizetable::Fold = rsizetable::fold_mods(t, load, mod_name)?;
        }
        pk.write_romfs(rsizetable::TABLE_PATH, &t.to_zs()?)?;
    }
    pk.swap()?;
    let _: PB = write_standalone_mod_toml(&pk.root, mod_name)?;
    let custom: bool = actors.values().any(|a| !a.in_place);
    let manifest: Manifest = Manifest {
        foundation_version: FOUNDATION_VERSION,
        catalogue_sha256: catalogue_sha256(),
        builder_version: builder_version(),
        custom,
        enhanced: opts.enhanced,
        extra_behaviors_sha256: extra_sha,
        built_files_sha256: built_sha,
        skipped,
        actors,
        projectiles,
        gamedata_flags: flag_list,
    };
    let _: PB = manifest.write(&pk.root)?;
    Ok(BuiltEnemies {
        root: pk.root,
        manifest,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fight::manifest::{COOP_SEED_FILE, MANIFEST_FILE};
    use crate::json::{self as jn, Json as J};

    fn romfs_dir() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Some(p)
        } else {
            eprintln!("skipped: set OOTRR_ROMFS");
            None
        }
    }

    fn temp_dir(name: &str) -> PB {
        let p: PB = std::env::temp_dir().join(format!("ootrr-t07-standalone-{name}"));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn feat_build_enemies_built_files_sha256_is_identical_across_hosts_and_passes_flow_loads() {
        let Some(romfs) = romfs_dir() else { return };
        let extra: PB = temp_dir("hosts-extra");
        let recipe: &str = concat!(
            r#"{"format": 2, "enemy": "Enemy_IronKnuckle_White", "base": "Enemy_IronKnuckle_White", "changes": ["#,
            r#"{"op": "behavior", "id": "mp_gate", "card": "gamedata_int_gte", "values": {"value": 2}},"#,
            r#"{"op": "behavior", "id": "beam", "card": "shooter_move", "values": {"range": 25.0}}"#,
            r#"]}"#
        );
        fs::write(extra.join("001-knuckle.json"), recipe).unwrap();

        let mut digests: Vec<String> = Vec::new();
        for (tag, host) in [("hookshot", Host::Hookshot), ("longshot", Host::Longshot), ("eden", Host::Eden)] {
            let load: PB = temp_dir(&format!("host-{tag}"));
            let opts: BuildEnemiesOpts = BuildEnemiesOpts {
                enhanced: false,
                extra_behaviors: Some(extra.clone()),
                strict_behaviors: true,
                actors: vec!["Enemy_C_KnuckleWhite".to_string()],
                host,
                ..BuildEnemiesOpts::default()
            };
            let built: BuiltEnemies = build_enemies(&romfs, &load, "t07-enemies", &opts).unwrap();
            assert!(!built.root.join(COOP_SEED_FILE).exists());
            assert!(built.root.join(MANIFEST_FILE).is_file());
            assert!(built.manifest.actors.contains_key("Enemy_IronKnuckle_White"));
            assert!(built.manifest.actors.contains_key("Enemy_C_KnuckleWhite"));
            assert!(!built.manifest.projectiles.is_empty());
            assert_eq!(built.manifest.projectiles[0].sync, "lasting_beam");
            assert_eq!(built.manifest.gamedata_flags.len(), 1);
            assert_eq!(built.manifest.gamedata_flags[0].name, ee::FIGHT_PLAYER_COUNT_FLAG);

            let mut rf: Romfs = Romfs::open(&romfs).unwrap();
            assert!(crate::flow_extra::analyzed::worked(&mut rf, &built.root.join("romfs")).unwrap().is_none());

            digests.push(built.manifest.built_files_sha256.clone());
            let _ = fs::remove_dir_all(&load);
        }
        assert_eq!(digests[0], digests[1]);
        assert_eq!(digests[1], digests[2]);

        let _ = fs::remove_dir_all(&extra);
    }

    #[test]
    fn feat_build_enemies_skips_broken_overlay_in_default_mode_and_fails_in_strict_mode() {
        let Some(romfs) = romfs_dir() else { return };
        let extra: PB = temp_dir("skip-extra");
        let good: &str = r#"{"format": 2, "enemy": "Enemy_IronKnuckle_White", "base": "Enemy_IronKnuckle_White", "changes": [], "multiplayer": [{"op": "behavior", "id": "g1", "card": "gamedata_int_gte", "values": {"value": 2}}]}"#;
        let bad_enemy: &str = r#"{"format": 2, "enemy": "Enemy_NotARealEnemy", "base": "Enemy_NotARealEnemy", "changes": [{"op": "behavior", "id": "g1", "card": "gamedata_int_gte", "values": {"value": 2}}]}"#;
        fs::write(extra.join("001-good.json"), good).unwrap();
        fs::write(extra.join("002-unknown-enemy.json"), bad_enemy).unwrap();

        let load: PB = temp_dir("skip-out");
        let relaxed: BuiltEnemies = build_enemies(
            &romfs,
            &load,
            "t07-skip",
            &BuildEnemiesOpts {
                enhanced: false,
                extra_behaviors: Some(extra.clone()),
                strict_behaviors: false,
                actors: Vec::new(),
                host: Host::Eden,
                ..BuildEnemiesOpts::default()
            },
        )
        .unwrap();
        assert!(relaxed.manifest.actors.contains_key("Enemy_IronKnuckle_White"));
        assert!(!relaxed.manifest.actors.contains_key("Enemy_NotARealEnemy"));
        assert_eq!(relaxed.manifest.skipped.len(), 1);
        assert_eq!(relaxed.manifest.skipped[0].file, "002-unknown-enemy.json");
        assert_eq!(relaxed.manifest.skipped[0].enemy, "Enemy_NotARealEnemy");
        let parsed: J = jn::parse(&fs::read_to_string(relaxed.root.join(MANIFEST_FILE)).unwrap()).unwrap();
        assert_eq!(parsed.get("skipped").and_then(J::as_arr).map(<[J]>::len), Some(1));

        let strict_load: PB = temp_dir("strict-out");
        let strict_res: Res<BuiltEnemies> = build_enemies(
            &romfs,
            &strict_load,
            "t07-strict",
            &BuildEnemiesOpts {
                enhanced: false,
                extra_behaviors: Some(extra.clone()),
                strict_behaviors: true,
                actors: Vec::new(),
                host: Host::Eden,
                ..BuildEnemiesOpts::default()
            },
        );
        assert!(strict_res.is_err());

        let _ = fs::remove_dir_all(&extra);
        let _ = fs::remove_dir_all(&load);
        let _ = fs::remove_dir_all(&strict_load);
    }

    #[test]
    fn feat_build_enemies_refuses_coop_seed_folder() {
        let Some(romfs) = romfs_dir() else { return };
        let load: PB = temp_dir("stack-refuse");
        let target: PB = Pack::root_for(&load, TITLE_ID, "existing-seed", Host::Hookshot).unwrap();
        fs::create_dir_all(&target).unwrap();
        fs::write(target.join(COOP_SEED_FILE), "seed-word\n").unwrap();

        let res: Res<BuiltEnemies> = build_enemies(
            &romfs,
            &load,
            "existing-seed",
            &BuildEnemiesOpts {
                enhanced: false,
                extra_behaviors: None,
                strict_behaviors: false,
                actors: Vec::new(),
                host: Host::Hookshot,
                ..BuildEnemiesOpts::default()
            },
        );
        assert!(res.is_err());
        let _ = fs::remove_dir_all(&load);
    }

    #[test]
    fn feat_build_enemies_skips_conflicting_feint_overlay_and_keeps_shipped_feint_on_clone() {
        let Some(romfs) = romfs_dir() else { return };
        let extra: PB = temp_dir("dup-feint-extra");
        let conflicting: &str = concat!(
            r#"{"format": 2, "enemy": "Enemy_IronKnuckle_White", "base": "Enemy_IronKnuckle_White", "changes": [], "enhanced": ["#,
            r#"{"op": "behavior", "id": "feint", "card": "feint", "values": {"chance": 50, "at": 17, "hold": 24, "command": "BasicAttack"}}"#,
            r#"]}"#
        );
        fs::write(extra.join("001-dup-feint.json"), conflicting).unwrap();

        let load: PB = temp_dir("dup-feint-relaxed");
        let built: BuiltEnemies = build_enemies(
            &romfs,
            &load,
            "t10-dup-feint",
            &BuildEnemiesOpts {
                enhanced: true,
                extra_behaviors: Some(extra.clone()),
                strict_behaviors: false,
                actors: vec!["Enemy_C_KnuckleWhite".to_string()],
                host: Host::Eden,
                ..BuildEnemiesOpts::default()
            },
        )
        .unwrap();
        assert_eq!(built.manifest.skipped.len(), 1);
        assert_eq!(built.manifest.skipped[0].enemy, "Enemy_IronKnuckle_White");
        assert!(built.manifest.actors.contains_key("Enemy_IronKnuckle_White"));
        assert!(built.manifest.actors.contains_key("Enemy_C_KnuckleWhite"));

        let mut rf: Romfs = Romfs::open(&romfs).unwrap();
        for actor in ["Enemy_IronKnuckle_White", "Enemy_C_KnuckleWhite"] {
            let pz: Vec<u8> = fs::read(built.root.join("romfs").join(pk::pack_of(actor))).unwrap();
            let raw: Vec<u8> = rf.zs.decompress(&pz).unwrap();
            let es: Vec<crate::sarc::Entry> = crate::sarc::parse(&raw).unwrap();
            let ar_entry: &crate::sarc::Entry = es
                .iter()
                .find(|e| e.name.contains(actor) && e.name.ends_with(".action.root.ainb"))
                .unwrap();
            let ar: crate::ainb::Ainb = crate::ainb::Ainb::parse(&ar_entry.data).unwrap();
            assert!(ar.cmd_root("BasicAttack:Feint").is_some(), "{actor} lost shipped wind-up feint");
            assert!(ar.cmd_root("BasicAttack:MidFeint").is_some(), "{actor} lost shipped mid-combo feint");
        }

        let strict_load: PB = temp_dir("dup-feint-strict");
        let strict_res: Res<BuiltEnemies> = build_enemies(
            &romfs,
            &strict_load,
            "t10-dup-feint-strict",
            &BuildEnemiesOpts {
                enhanced: true,
                extra_behaviors: Some(extra.clone()),
                strict_behaviors: true,
                actors: vec!["Enemy_C_KnuckleWhite".to_string()],
                host: Host::Eden,
                ..BuildEnemiesOpts::default()
            },
        );
        assert!(strict_res.is_err());

        let _ = fs::remove_dir_all(&extra);
        let _ = fs::remove_dir_all(&load);
        let _ = fs::remove_dir_all(&strict_load);
    }

    #[test]
    fn feat_build_enemies_applies_good_file_to_vanilla_and_clone_when_second_file_for_same_enemy_fails() {
        let Some(romfs) = romfs_dir() else { return };
        let extra: PB = temp_dir("good-and-bad-same-enemy");
        let good: &str = r#"{"format": 2, "enemy": "Enemy_IronKnuckle_White", "base": "Enemy_IronKnuckle_White", "changes": [], "multiplayer": [{"op": "behavior", "id": "g1", "card": "gamedata_int_gte", "values": {"value": 2}}]}"#;
        let bad: &str = r#"{"format": 2, "enemy": "Enemy_IronKnuckle_White", "base": "Enemy_IronKnuckle_White", "unknown_key": 1, "changes": []}"#;
        fs::write(extra.join("001-good.json"), good).unwrap();
        fs::write(extra.join("002-bad.json"), bad).unwrap();

        let load: PB = temp_dir("good-and-bad-out");
        let built: BuiltEnemies = build_enemies(
            &romfs,
            &load,
            "good-and-bad",
            &BuildEnemiesOpts {
                enhanced: false,
                extra_behaviors: Some(extra.clone()),
                strict_behaviors: false,
                actors: vec!["Enemy_C_KnuckleWhite".to_string()],
                host: Host::Eden,
                ..BuildEnemiesOpts::default()
            },
        )
        .unwrap();
        assert_eq!(built.manifest.skipped.len(), 1);
        assert_eq!(built.manifest.skipped[0].file, "002-bad.json");
        assert_eq!(built.manifest.skipped[0].enemy, "Enemy_IronKnuckle_White");
        assert!(built.manifest.actors.contains_key("Enemy_IronKnuckle_White"));
        assert!(built.manifest.actors.contains_key("Enemy_C_KnuckleWhite"));
        assert_eq!(built.manifest.gamedata_flags.len(), 1);
        assert_eq!(built.manifest.gamedata_flags[0].name, ee::FIGHT_PLAYER_COUNT_FLAG);

        let mut rf: Romfs = Romfs::open(&romfs).unwrap();
        for actor in ["Enemy_IronKnuckle_White", "Enemy_C_KnuckleWhite"] {
            let pz: Vec<u8> = fs::read(built.root.join("romfs").join(pk::pack_of(actor))).unwrap();
            let raw: Vec<u8> = rf.zs.decompress(&pz).unwrap();
            let es: Vec<crate::sarc::Entry> = crate::sarc::parse(&raw).unwrap();
            let ar_entry: &crate::sarc::Entry = es
                .iter()
                .find(|e| e.name.contains(actor) && e.name.ends_with(".action.root.ainb"))
                .unwrap();
            assert!(ar_entry.data.windows(ee::FIGHT_PLAYER_COUNT_FLAG.len()).any(|w| w == ee::FIGHT_PLAYER_COUNT_FLAG.as_bytes()), "{actor} missing 001-good.json");
        }

        let _ = fs::remove_dir_all(&extra);
        let _ = fs::remove_dir_all(&load);
    }

    #[test]
    fn feat_write_clone_with_fallback_drops_clone_overlay_without_mutating_siblings() {
        let dir: PB = temp_dir("fallback-unit");
        let base_ov: &str = r#"{"format": 2, "enemy": "Enemy_IronKnuckle_White", "base": "Enemy_IronKnuckle_White", "changes": [{"op": "behavior", "id": "g1", "card": "gamedata_int_gte", "values": {"value": 2}}]}"#;
        let clone_a: &str = r#"{"format": 2, "enemy": "Enemy_C_KnuckleWhite", "base": "Enemy_IronKnuckle_White", "changes": [], "multiplayer": [{"op": "behavior", "id": "c1", "card": "gamedata_int_gte", "values": {"value": 2}}]}"#;
        fs::write(dir.join("001-base.json"), base_ov).unwrap();
        fs::write(dir.join("002-clone-a.json"), clone_a).unwrap();

        let loaded: LoadedExtra = load_dir(&dir, false).unwrap();
        let mut skipped: Vec<SkippedEntry> = Vec::new();
        let mut warnings: Vec<String> = Vec::new();
        let (layers, _): (Layers, BS<String>) = loaded.build_layers(false, false, &mut skipped, &mut warnings).unwrap();

        let (seen_a, applied_a): (bool, Vec<String>) = write_clone_with_fallback(
            "Enemy_C_KnuckleWhite",
            "Enemy_IronKnuckle_White",
            &layers,
            false,
            &mut skipped,
            &mut warnings,
            |l| {
                if l.overlays.contains_key("Enemy_C_KnuckleWhite") {
                    Err(E::Msg("bad clone overlay".to_string()))
                } else {
                    Ok(l.bases.contains_key("Enemy_IronKnuckle_White"))
                }
            },
        )
        .unwrap();
        assert!(seen_a);
        assert_eq!(applied_a, vec!["changes".to_string(), "multiplayer".to_string()]);
        assert_eq!(skipped.len(), 1);
        assert_eq!(skipped[0].file, "002-clone-a.json");
        assert_eq!(skipped[0].enemy, "Enemy_C_KnuckleWhite");
        assert!(layers.overlays.contains_key("Enemy_C_KnuckleWhite"));
        assert!(layers.bases.contains_key("Enemy_IronKnuckle_White"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn feat_build_enemies_falls_back_on_clone_apply_failure_and_reports_applied_layers() {
        let Some(romfs) = romfs_dir() else { return };
        let extra: PB = temp_dir("clone-fallback-e2e");
        let bad_clone: &str = concat!(
            r#"{"format": 2, "enemy": "Enemy_C_KnuckleWhite", "base": "Enemy_IronKnuckle_White", "changes": [], "multiplayer": ["#,
            r#"{"op": "override", "id": "nonexistent_card", "card": "can_hurt_other_enemies", "values": {"enabled": false}}"#,
            r#"]}"#
        );
        fs::write(extra.join("001-bad-clone.json"), bad_clone).unwrap();

        let load: PB = temp_dir("clone-fallback-e2e-out");
        let built: BuiltEnemies = build_enemies(
            &romfs,
            &load,
            "clone-fallback",
            &BuildEnemiesOpts {
                enhanced: false,
                extra_behaviors: Some(extra.clone()),
                strict_behaviors: false,
                actors: vec!["Enemy_C_KnuckleWhite".to_string()],
                host: Host::Eden,
                ..BuildEnemiesOpts::default()
            },
        )
        .unwrap();
        assert_eq!(built.manifest.skipped.len(), 1);
        assert_eq!(built.manifest.skipped[0].file, "001-bad-clone.json");
        assert_eq!(built.manifest.skipped[0].enemy, "Enemy_C_KnuckleWhite");
        let actor_entry: &ManifestActor = built.manifest.actors.get("Enemy_C_KnuckleWhite").unwrap();
        assert_eq!(actor_entry.layers, vec!["changes".to_string()]);

        let _ = fs::remove_dir_all(&extra);
        let _ = fs::remove_dir_all(&load);
    }

    #[test]
    fn feat_build_enemies_only_and_rstb_pad_and_extra_clone() {
        let Some(romfs) = romfs_dir() else { return };
        let extra: PB = temp_dir("only-pad-clone");
        let clone_json: &str = concat!(
            r#"{"format": 2, "enemy": "Enemy_C_WolfosTest", "base": "Enemy_Wolfos_White", "changes": ["#,
            r#"{"op": "behavior", "id": "poc_disengage", "card": "attack_chain", "values": {"trigger": "BasicAttack", "variation": "Disengage", "chance": 100, "steps": ["BasicAttack", "BackFlip"], "cut": 150, "gap": 0, "recovery": 26, "recover_as": "Wait"}}"#,
            r#"]}"#
        );
        fs::write(extra.join("Enemy_C_WolfosTest.json"), clone_json).unwrap();

        let load_unpadded: PB = temp_dir("only-unpadded");
        let built_unpadded: BuiltEnemies = build_enemies(
            &romfs,
            &load_unpadded,
            "only-unpadded",
            &BuildEnemiesOpts {
                enhanced: true,
                extra_behaviors: Some(extra.clone()),
                strict_behaviors: true,
                actors: vec!["Enemy_C_WolfosTest".to_string()],
                only: vec!["Enemy_Wolfos_White".to_string()],
                rstb_pad_kb: 0,
                host: Host::Longshot,
            },
        )
        .unwrap();
        assert_eq!(built_unpadded.manifest.actors.len(), 2);
        assert!(built_unpadded.manifest.actors.contains_key("Enemy_C_WolfosTest"));
        assert!(built_unpadded.manifest.actors.contains_key("Enemy_Wolfos_White"));
        assert_eq!(built_unpadded.manifest.skipped.len(), 0);

        let load_padded: PB = temp_dir("only-padded");
        let built_padded: BuiltEnemies = build_enemies(
            &romfs,
            &load_padded,
            "only-padded",
            &BuildEnemiesOpts {
                enhanced: true,
                extra_behaviors: Some(extra.clone()),
                strict_behaviors: true,
                actors: vec!["Enemy_C_WolfosTest".to_string()],
                only: vec!["Enemy_Wolfos_White".to_string()],
                rstb_pad_kb: 256,
                host: Host::Longshot,
            },
        )
        .unwrap();
        let mut rf: Romfs = Romfs::open(&romfs).unwrap();
        let raw_a: Vec<u8> = rf.zs.decompress(&fs::read(built_unpadded.root.join("romfs").join(rsizetable::TABLE_PATH)).unwrap()).unwrap();
        let raw_b: Vec<u8> = rf.zs.decompress(&fs::read(built_padded.root.join("romfs").join(rsizetable::TABLE_PATH)).unwrap()).unwrap();
        let rst_a: Rst = Rst::parse(&raw_a).unwrap();
        let rst_b: Rst = Rst::parse(&raw_b).unwrap();
        let key: String = pk::pack_of("Enemy_Wolfos_White");
        assert_eq!(rst_b.get(&key).unwrap(), rst_a.get(&key).unwrap() + 256 * 1024);

        let _ = fs::remove_dir_all(&extra);
        let _ = fs::remove_dir_all(&load_unpadded);
        let _ = fs::remove_dir_all(&load_padded);
    }

    #[test]
    fn feat_build_enemies_always_adds_the_hookshot_shock_to_the_picked_enemies() {
        let Some(romfs) = romfs_dir() else { return };
        for enhanced in [true, false] {
            let load: PB = temp_dir(&format!("hookshock-{enhanced}"));
            let built: BuiltEnemies = build_enemies(
                &romfs,
                &load,
                "hookshock",
                &BuildEnemiesOpts {
                    enhanced,
                    extra_behaviors: None,
                    strict_behaviors: true,
                    actors: Vec::new(),
                    only: vec!["Enemy_Biri".to_string(), "Enemy_Tentacle_Blue".to_string()],
                    rstb_pad_kb: 0,
                    host: Host::Longshot,
                },
            )
            .unwrap();
            let with: Vec<&str> = built.manifest.actors.iter().filter(|(_, a)| a.layers.iter().any(|l| l == "base")).map(|(n, _)| n.as_str()).collect();
            let want: Vec<&str> = vec!["Enemy_Biri", "Enemy_Tentacle_Blue", "Enemy_Tentacle_Green", "Enemy_Tentacle_Red"];
            assert_eq!(with, want);
            assert!(built.root.join("romfs").join(ce::leevers::GLOBAL).is_file());
            assert!(!built.root.join("romfs").join(pk::pack_of("Enemy_DungeonBoss_Barinade")).is_file());
            let _ = fs::remove_dir_all(&load);
        }
    }
}
