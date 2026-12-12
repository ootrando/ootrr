//! Manual, reward-specific finishes for shuffled containers.
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::byml::{Byml, Node};
use crate::chest_size::{self, Ctx};
use crate::error::{Error, Res};
use crate::pickup_pack::rows;
use crate::placement::hash_of;
use crate::pot_slice::{data::Kind, targets::Give, twin};
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst};
use crate::settings::seed::SeedFile;
use crate::slice::data::Data;
use crate::staging::{self, Out};
use crate::{sarc, song_models::rename, tex::repaint};

const LARGE_CHEST_ANIM: &str = "Obj_TBox_A_02_Animation";
const LARGE_CHEST_CLIP: &str = "Obj_TBox_A_02_Color";
const FLYING_CLIP: &str = "Enemy_FlyingPot_Color";
const FLYING: &str = "Enemy_FlyingPot";
const FLYING_MODEL: &str = "Component/ModelInfo/Enemy_FlyingPot.engine__component__ModelInfo.bgyml";
const FLYING_ALBEDOS: [&str; 7] = [
    "Rock_Pot_A_Alb",
    "Rock_Pot_A_02_Alb",
    "Rock_Pot_A_03_Alb",
    "Rock_Pot_A_04_Alb",
    "Rock_Pot_A_05_Alb",
    "Rock_Pot_A_06_Alb",
    "Rock_Pot_A_07_Alb",
];

/// Tracks each variant's stock size-table entry, including components inside
/// actor packs. A clone needs its own allocation even when its size is unchanged.
#[derive(Default)]
pub struct Staged {
    pub outputs: Vec<Out>,
    pub count: usize,
    peers: BTreeMap<String, (String, usize, usize)>,
}

impl Staged {
    fn clone_resource(&mut self, mut out: Out, path: String) {
        self.peers
            .insert(path.clone(), (out.path, out.old, out.new));
        out.path = path;
        self.outputs.push(out);
    }

    /// Budget cloned assets from their stock entries, then account for any
    /// growth in existing scenes and tables using the normal staging rules.
    pub fn grow(&self, rf: &mut Romfs, table: &mut Rst) -> Res<usize> {
        let mut count = 0;
        for (name, (source, old, new)) in &self.peers {
            if let Some(size) = table.get(source) {
                let delta =
                    rsizetable::align(*new as u64).saturating_sub(rsizetable::align(*old as u64));
                let size = u32::try_from(u64::from(size) + delta)
                    .map_err(|_| Error::Format("breakable texture resource size overflow"))?;
                table.set_size(name, size)?;
                count += 1;
            }
        }
        for out in &self.outputs {
            if !self.peers.contains_key(&out.path) {
                count += staging::grow_out(rf, table, out)?;
            }
        }
        Ok(count)
    }
}

use crate::colors::containers::{Category, part_id};

/// Use the game's existing major-item classification after handling reward
/// families with their own color controls.
fn category(item: &crate::slice::data::Item, major: bool) -> Category {
    match item.kind.as_str() {
        "BossKey" | "GanonBossKey" => Category::BossKey,
        "SmallKey"
        | "KeyRing"
        | "SmallKeyRing"
        | "HideoutSmallKey"
        | "HideoutSmallKeyRing"
        | "TCGSmallKey"
        | "TCGSmallKeyRing" => Category::SmallKey,
        _ if item.name == "Heart Container" => Category::Heart,
        _ if item.name.starts_with("Piece of Heart") => Category::Piece,
        _ if item.name == "Gold Skulltula Token" => Category::Skull,
        _ if major => Category::Major,
        _ => Category::Junk,
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Finish {
    category: Category,
    colors: [Option<[u8; 3]>; 2],
}

impl Finish {
    // Ignore non-RGB choices here as well as at the input boundary. The
    // placement pass handles unpainted junk pots when a pot palette is active.
    fn get(picks: &crate::colors::Picks, group: &str, category: Category) -> Option<Self> {
        let colors =
            [false, true].map(
                |accent| match picks.get(&part_id(group, category, accent)) {
                    Some(crate::colors::Pick::Rgb(rgb)) => Some(*rgb),
                    _ => None,
                },
            );
        colors
            .iter()
            .any(Option::is_some)
            .then_some(Self { category, colors })
    }

    /// Apply the chosen hue without flattening the stock texture's light and
    /// dark detail. An unset tone keeps the underlying stock pixels.
    fn paint(self, pixel: [u8; 3], accent: bool) -> [u8; 3] {
        let Some(rgb) = self.colors[usize::from(accent)] else {
            return pixel;
        };
        let light = crate::tex::shift::luma(pixel.map(|v| f32::from(v) / 255.0));
        rgb.map(|channel| (f32::from(channel) * (0.35 + 1.10 * light)).min(255.0) as u8)
    }

    /// The wooden and metal regions share an albedo on the standard chests.
    /// Blend at the color boundary to avoid a hard edge in filtered mipmaps.
    fn chest(self, pixel: [u8; 3]) -> [u8; 3] {
        let [r, _, b] = pixel;
        let wood = ((f32::from(r.saturating_sub(b)) - 26.0) / 36.0).clamp(0.0, 1.0);
        let a = self.paint(pixel, false);
        let b = self.paint(pixel, true);
        std::array::from_fn(|i| (wood * f32::from(a[i]) + (1.0 - wood) * f32::from(b[i])) as u8)
    }
}

const POT_ALBEDO_PREFIX: &str = "Rock_Pot_A_";
const WOOD_CRATE_ATLAS: &str = "Obj_BrokenBox_A_04_Alb";

// Full diagonal beam islands, traced on the 512×512 wooden crate atlas.
// The intact crate's numbered texture probe locates the ends omitted from
// the fracture mesh. Shared UVs on other islands keep the body color.
const CROSSBEAM_ISLANDS: &[&[(f32, f32)]] = &[
    &[
        (309., 370.),
        (310., 256.),
        (316., 246.),
        (331., 247.),
        (345., 252.),
        (351., 375.),
        (340., 379.),
        (316., 379.),
    ],
    &[
        (425., 392.),
        (429., 277.),
        (438., 272.),
        (450., 273.),
        (466., 280.),
        (473., 396.),
        (468., 401.),
        (436., 401.),
    ],
];

fn on_crossbeam(u: f32, v: f32) -> bool {
    let (x, y) = (u * 512.0, v * 512.0);
    CROSSBEAM_ISLANDS.iter().any(|polygon| {
        polygon
            .iter()
            .zip(polygon.iter().cycle().skip(1))
            .all(|(&(ax, ay), &(bx, by))| (bx - ax) * (y - ay) - (by - ay) * (x - ax) >= 0.0)
    })
}

// Texture and model names are patched in place, so the finish code replaces
// a single character and keeps the original string length.
fn code(style: Finish) -> char {
    ['K', 'B', 'P', 'H', 'S', 'M', 'J'][style.category as usize]
}

fn value<'a>(node: &'a Node, key: &str) -> Res<&'a str> {
    node.get(key)
        .and_then(Node::as_str)
        .ok_or_else(|| Error::Msg(format!("breakable texture: missing {key}")))
}

fn actor_name(source: &str, style: Finish) -> String {
    if source.starts_with(FLYING) {
        source.replacen(FLYING, &format!("Enemy_Flyin{}Pot", code(style)), 1)
    } else {
        source.replacen("_A_", &format!("_{}_", code(style)), 1)
    }
}

// ModelInfo, GameActorInfo and ActorInfo all participate in loading material
// animations. Give the private project and clip the same names at every layer.
fn remap_material_animation(node: &mut Node, project: &str, clip: &str, style: Finish) {
    let new_project = actor_name(project, style);
    let new_clip = actor_name(clip, style);
    let remap = |path: &str| path.replace(project, &new_project).replace(clip, &new_clip);
    if let Some(name) = node.get(crate::soul_model::FMAB_ROW).and_then(Node::as_str) {
        node.set(crate::soul_model::FMAB_ROW, Node::Str(remap(name)));
    }
    if let Some(variants) = node.get_mut(rows::VARIATION).and_then(Node::as_arr_mut) {
        for variant in variants {
            if let Some(path) = variant.get("Fmab").and_then(Node::as_str) {
                variant.set("Fmab", Node::Str(remap(path)));
            }
        }
    }
}

fn remap_animation_resource(node: &mut Node, source: &str, target: &str) {
    if let Some(resources) = node.get_mut("AnimationResources").and_then(Node::as_arr_mut) {
        for resource in resources {
            if resource.get("ModelProjectName").and_then(Node::as_str) == Some(source) {
                resource.set("ModelProjectName", Node::Str(target.to_string()));
            }
        }
    }
}

fn material_animation(fmdb: &str) -> Option<(&'static str, &'static str)> {
    match fmdb {
        "Obj_TBox_A_02" => Some((LARGE_CHEST_ANIM, LARGE_CHEST_CLIP)),
        FLYING => Some((FLYING, FLYING_CLIP)),
        _ => None,
    }
}

/// Resolve each selected category to the actual built actor by scene and hash.
/// No variant is generated unless a shuffled container uses a selected color.
pub(crate) fn stage(
    rf: &mut Romfs,
    work: &Path,
    data: &Data,
    seed: &SeedFile,
    targets: &[Give],
    ctx: &Ctx,
    twins: &twin::Plan,
    picks: &crate::colors::Picks,
) -> Res<Staged> {
    // Key by both scene and placement hash so alternate appearances of the
    // same location can be resolved against the correct built scene.
    let mut maps = BTreeMap::<&str, BTreeMap<u64, (Option<Kind>, Finish)>>::new();
    let pot_palette = Category::ALL.into_iter().any(|category| {
        [false, true].into_iter().any(|accent| picks.contains_key(&part_id("pot", category, accent)))
    });
    let twin_by_location: BTreeMap<_, _> = twins
        .spots
        .iter()
        .map(|spot| ((spot.file.as_str(), spot.hash), spot))
        .collect();
    if pot_palette {
        // The twin plan is the source of truth for every shuffled pot that
        // would render gold. Start those placements at stock clay, including
        // categories with no manual colour, then layer selected finishes below.
        // The original actor and the flag and pickup links remain untouched.
        let original = Finish { category: Category::Junk, colors: [None, None] };
        for spot in &twins.spots {
            if Kind::Pot.gyaml(spot.kind.from) {
                maps.entry(spot.file.as_str()).or_default()
                    .insert(spot.hash, (Some(Kind::Pot), original));
            }
        }
    }
    for target in targets {
        let group = match target.kind {
            Kind::Pot | Kind::Flying => "pot",
            Kind::Crate => "crate",
            _ => continue,
        };
        let Some(item) = data.item(&target.item) else {
            continue;
        };
        let major = data
            .pots
            .get(&target.name)
            .is_some_and(|loc| chest_size::major(item, &chest_size::at(loc), ctx));
        if let Some(style) = Finish::get(picks, group, category(item, major)) {
            for file in &target.files {
                maps.entry(file)
                    .or_default()
                    .insert(target.hash, (Some(target.kind), style));
            }
        }
    }
    for (loc, item) in &seed.placements {
        let (Some(loc), Some(item)) = (data.cat.by_name(loc), data.item(item)) else {
            continue;
        };
        if !matches!(loc.kind.as_str(), "chest" | "bossheart") {
            continue;
        }
        let major = chest_size::major(item, &chest_size::at(loc), ctx);
        if let Some(style) = Finish::get(picks, "chest", category(item, major)) {
            for reference in &loc.refs {
                for file in &reference.files {
                    maps.entry(file)
                        .or_default()
                        .insert(reference.hash, (None, style));
                }
            }
        }
    }
    let mut staged = Staged::default();
    let mut variants = BTreeSet::new();
    let work = work.to_path_buf();
    for (file, targets) in maps {
        let raw = staging::banc_raw(rf, file, Some(&work))?;
        let mut byml = Byml::parse(&raw)?;
        let actors = byml
            .root
            .get_mut("Actors")
            .and_then(Node::as_arr_mut)
            .ok_or(Error::Format("breakable texture: stage has no actors"))?;
        let targets: BTreeMap<_, _> = targets
            .into_iter()
            .map(|(hash, (kind, style))| {
                let twin = twin_by_location.get(&(file, hash)).copied();
                (twin.map_or(hash, |spot| spot.twin), (kind, style, twin))
            })
            .collect();
        let before = staged.count;
        for actor in actors {
            let Some((kind, style, twin)) =
                hash_of(actor).and_then(|hash| targets.get(&hash)).copied()
            else {
                continue;
            };
            let source = value(actor, "Gyaml")?;
            let stock = twin
                .filter(|spot| source == spot.kind.name())
                .map_or(source, |spot| spot.kind.from);
            if kind.map_or_else(|| is_chest(stock), |kind| kind.gyaml(stock)) {
                variants.insert((stock.to_string(), style, twin.is_some()));
                actor.set(
                    "Gyaml",
                    Node::Str(styled_actor_name(stock, style, twin.is_some())),
                );
                staged.count += 1;
            }
        }
        if staged.count != before {
            staged
                .outputs
                .push(staging::banc_out(rf, file, raw.len(), &byml.write()?)?);
        }
    }
    if variants.is_empty() {
        return Ok(staged);
    }

    // Register only the variants used in scenes. The game looks up actor
    // metadata and tags by actor name, so cloned packs need matching rows.
    let mut rows_to_clone = Vec::new();
    let deaths = if variants.iter().any(|(_, _, twin)| *twin) {
        twin::pack::deaths(rf)?
    } else {
        Vec::new()
    };
    for (source, style, is_twin) in variants {
        let actor = styled_actor_name(&source, style, is_twin);
        let (project, fmdb, material) = stage_variant(
            rf,
            &mut staged,
            &source,
            &actor,
            style,
            if is_twin { &deaths } else { &[] },
        )?;
        rows_to_clone.push((source, actor, project, fmdb, is_twin, style, material));
    }
    for table in [rows::ACTOR_INFO, rows::GAME_ACTOR_INFO] {
        staging::edit_staged(rf, &mut staged.outputs, &work, table, true, |raw| {
            let mut byml = Byml::parse(raw)?;
            for (source, actor, project, fmdb, is_twin, style, material) in &rows_to_clone {
                let Some(mut row) = rows::find(&byml, source).cloned() else {
                    if table == rows::GAME_ACTOR_INFO {
                        continue;
                    }
                    return Err(Error::Msg(format!(
                        "breakable texture: missing ActorInfo for {source}"
                    )));
                };
                row.set(rows::ROW_ID, Node::Str(actor.clone()));
                if table == rows::ACTOR_INFO {
                    let original = value(&row, "ModelProjectName")?.to_string();
                    row.set("ModelProjectName", Node::Str(project.clone()));
                    row.set("FmdbName", Node::Str(fmdb.clone()));
                    remap_animation_resource(&mut row, &original, project);
                    if let Some((anim, _)) = material {
                        remap_animation_resource(&mut row, anim, &actor_name(anim, *style));
                    }
                } else {
                    row.remove("IsBakeCaster");
                    if *is_twin {
                        row.remove(rows::RESPAWN);
                    }
                }
                if let Some((anim, clip)) = material {
                    remap_material_animation(&mut row, anim, clip, *style);
                }
                rows::insert(&mut byml, row)?;
            }
            byml.write()
        })?;
    }
    use crate::pickup_pack::tag::{TAG, Table};
    staging::edit_staged(rf, &mut staged.outputs, &work, TAG, true, |raw| {
        let mut table = Table::parse(raw)?;
        for (source, actor, ..) in &rows_to_clone {
            let tags = table.tags_of(source);
            if !tags.is_empty() {
                table.insert(actor, &tags)?;
            }
        }
        table.write()
    })?;
    Ok(staged)
}

// A twin and a stock actor can share the same appearance, but the twin needs
// its own actor pack so it retains the upstream breakable lifecycle.
fn styled_actor_name(source: &str, style: Finish, is_twin: bool) -> String {
    let name = actor_name(source, style);
    if is_twin && style.colors == [None, None] {
        return format!("{source}_ClayTwin");
    }
    if is_twin {
        format!("{name}_Twin")
    } else {
        name
    }
}

/// Clone the actor's appearance references and preserve its gameplay
/// components. Give the cloned model and texture their own resource names so
/// they can be loaded beside the original in the same room.
fn stage_variant(
    rf: &mut Romfs,
    staged: &mut Staged,
    source: &str,
    actor: &str,
    style: Finish,
    deaths: &[sarc::Entry],
) -> Res<(String, String, Option<(&'static str, &'static str)>)> {
    let pack = |name| format!("Pack/Actor/{name}.pack.zs");
    let actor_param = |name| format!("Actor/{name}.engine__actor__ActorParam.bgyml");
    let original = actor_param(source);
    let raw = rf.read_zs(&pack(source))?;
    let mut files = sarc::parse(&raw)?;
    let original_entry = sarc::get(&files, &original)
        .ok_or(Error::Format("breakable texture: missing actor parameters"))?;
    let mut root = Byml::parse(&original_entry.data)?;
    let components = root
        .root
        .get_mut("Components")
        .ok_or(Error::Format("breakable texture: missing actor components"))?;

    let chest = is_chest(source);
    let model_path = components
        .get("ModelInfoRef")
        .and_then(Node::as_str)
        .or_else(|| {
            chest.then_some("?Component/ModelInfo/Obj_TBox_A_01.engine__component__ModelInfo.bgyml")
        })
        .ok_or(Error::Format("container texture: missing ModelInfoRef"))?
        .trim_start_matches('?')
        .to_string();
    let flying = source.starts_with(FLYING);
    let mut model = read_entry(&files, &model_path)?;
    // NoBake and special chest actors may inherit their visual binding. Read
    // that binding from the original pack before assigning a private model.
    if chest && model.root.get("ModelProjectName").is_none() {
        let parent = value(&model.root, "$parent")?;
        let packed = parent
            .strip_prefix("Work/")
            .and_then(|v| v.strip_suffix(".gyml"))
            .ok_or(Error::Format("container texture: invalid ModelInfo parent"))?;
        model = read_entry(&files, &format!("{packed}.bgyml"))?;
    }
    // Flying pots keep a separate material-animation wrapper. Its references
    // are edited below, while the underlying binding gives the actual mesh.
    let binding = if flying {
        read_entry(&files, FLYING_MODEL)?
    } else {
        model.clone()
    };
    let old_project = value(&binding.root, "ModelProjectName")?.to_string();
    let model_name = binding
        .root
        .get("FmdbName")
        .and_then(Node::as_str)
        .unwrap_or(&old_project)
        .to_string();
    // An unpainted twin can share the original meshes and textures outright.
    // It still needs its own actor pack to retain the shuffled reward lifecycle.
    let painted = style.colors.iter().any(Option::is_some);
    let project = if !painted {
        old_project.clone()
    } else if flying {
        format!("Enemy_Flyin{}Pot", code(style))
    } else if chest {
        let mut name = actor_name(&old_project, style);
        if old_project == "Obj_TBox_A" {
            name = format!("Obj_TBox_{}", code(style));
        }
        name
    } else {
        variant_project(
            &old_project,
            source.as_bytes()[source.len() - 1] as char,
            style,
        )
    };
    let material = material_animation(&model_name);
    if let Some((anim, clip)) = material {
        remap_material_animation(&mut model.root, anim, clip, style);
    }
    if model_name == "Obj_TBox_A_02" {
        // The large chest's animation component preloads a separate project.
        // The NoBake actor inherits this same component from the regular chest.
        let file = format!("Component/AnimationParam/{model_name}.engine__component__AnimationParam.bgyml");
        let mut params = read_entry(&files, &file)?;
        remap_animation_resource(&mut params.root, LARGE_CHEST_ANIM, &actor_name(LARGE_CHEST_ANIM, style));
        remap_animation_resource(&mut params.root, &old_project, &project);
        let new_file = format!("Component/AnimationParam/{actor}.engine__component__AnimationParam.bgyml");
        let bytes = params.write()?;
        let old_len = sarc::get(&files, &file).unwrap().data.len();
        staged.peers.insert(new_file.clone(), (file, old_len, bytes.len()));
        components.set("AnimationRef", Node::Str(format!("?{new_file}")));
        sarc::set(&mut files, &new_file, bytes);
    }
    let destruction_path = match components.get("DestructionRef").and_then(Node::as_str) {
        Some(path) => Some(path.trim_start_matches('?').to_string()),
        // The stone crate inherits the standard wooden crate's destruction binding.
        None if source == "Obj_BrokenBox_A_03" => Some(
            "Destruction/Obj_BrokenBox_A_01.engine__component__DestructionParam.bgyml".to_string(),
        ),
        None => None,
    };
    // A room can load stock, gold and several custom finishes of one pot
    // model together. Give each finish a private mesh name as well as a private
    // project so the model cache cannot reuse a differently coloured mesh.
    let rename_model = |name: &str| {
        if painted { actor_name(name, style) } else { name.to_string() }
    };
    let new_model_name = rename_model(&model_name);
    let mut models = vec![(
        "ModelInfoRef",
        "Component/ModelInfo",
        model_path,
        "ModelInfo",
        model,
        old_project.clone(),
        project.clone(),
        model_name.clone(),
        new_model_name.clone(),
    )];
    if let Some(path) = destruction_path {
        let params = read_entry(&files, &path)?;
        let old = value(&params.root, "ModelProjectName")?.to_string();
        let fmdb = value(&params.root, "FmdbName")?.to_string();
        let new_project = if flying {
            let id = fmdb
                .trim_end_matches("_fracture")
                .as_bytes()
                .last()
                .copied()
                .ok_or(Error::Format(
                    "flying pot texture: no fracture model number",
                ))?;
            variant_project(&old, id as char, style)
        } else {
            project.clone()
        };
        let new_fmdb = rename_model(&fmdb);
        models.push((
            "DestructionRef",
            "Destruction",
            path,
            "DestructionParam",
            params,
            old,
            new_project,
            fmdb,
            new_fmdb,
        ));
    }
    for (key, folder, file, suffix, params, _, model_project, _, new_name) in &mut models {
        let new_file = format!("{folder}/{actor}.engine__component__{suffix}.bgyml");
        params
            .root
            .set("ModelProjectName", Node::Str(model_project.clone()));
        params.root.set("FmdbName", Node::Str(new_name.clone()));
        let bytes = params.write()?;
        let old_len = sarc::get(&files, file).unwrap().data.len();
        staged
            .peers
            .insert(new_file.clone(), (file.clone(), old_len, bytes.len()));
        components.set(*key, Node::Str(format!("?{new_file}")));
        sarc::set(&mut files, &new_file, bytes);
    }
    components.remove("BancPrimitiveModelComponentRef");
    // Reuse the gold twin’s actor settings and death components. The cosmetic
    // variant still has to drive the same pickup-reveal logic when broken.
    if !deaths.is_empty() {
        components.set(
            twin::pack::SETTING,
            Node::Str(twin::pack::ALWAYS.to_string()),
        );
        components.set(
            twin::pack::DEATH,
            Node::Str(format!("?{}", twin::pack::DEATHS[0])),
        );
        for entry in deaths {
            sarc::set(&mut files, &entry.name, entry.data.clone());
        }
    }
    let bytes = root.write()?;
    let new_param = actor_param(actor);
    let entry = files
        .iter_mut()
        .find(|entry| entry.name == original)
        .unwrap();
    staged
        .peers
        .insert(new_param.clone(), (original, entry.data.len(), bytes.len()));
    entry.name = new_param;
    entry.data = bytes;
    let out = staging::rewrite(rf, &pack(source), |_| sarc::write(&files))?;
    staged.clone_resource(out, pack(actor));
    if !painted {
        return Ok((project, new_model_name, None));
    }

    // Intact and fractured meshes can reference the same albedo. Stage each
    // cloned model and texture once even if several packs point to it.
    for (_, _, _, _, _, source_project, target_project, fmdb, new_fmdb) in &models {
        let old_resource = format!("{source_project}.{fmdb}");
        let resource = format!("{target_project}.{new_fmdb}");
        let path = format!("Model/{resource}.bfres.zs");
        if staged.peers.contains_key(&path) {
            continue;
        }
        let albedos = albedos_of(fmdb)?
            .into_iter()
            .map(|name| {
                let target = stage_texture(rf, staged, &name, style)?;
                Ok((name, target))
            })
            .collect::<Res<Vec<_>>>()?;
        let out = staging::rewrite(rf, &format!("Model/{old_resource}.bfres.zs"), |raw| {
            let mut bytes = raw.to_vec();
            checked_rename(&mut bytes, &old_resource, &resource)?;
            if fmdb != new_fmdb {
                let length = char::from(
                    u8::try_from(fmdb.len())
                        .map_err(|_| Error::Format("container model name too long"))?,
                );
                checked_rename(
                    &mut bytes,
                    &format!("{length}\0{fmdb}\0"),
                    &format!("{length}\0{new_fmdb}\0"),
                )?;
            }
            for (name, target) in &albedos {
                checked_rename(&mut bytes, name, target)?;
            }
            Ok(bytes)
        })?;
        staged.clone_resource(out, path);
    }
    // The large chest's material animation switches between two albedos,
    // so both frames must reference the custom textures.
    if model_name == "Obj_TBox_A_02" {
        let chest_anim = LARGE_CHEST_ANIM;
        let colored_anim = actor_name(chest_anim, style);
        let path = format!("Model/{colored_anim}.anim.bfres.zs");
        if !staged.peers.contains_key(&path) {
            let a = stage_texture(rf, staged, "Mt_Obj_TBox_A_02_Alb.00", style)?;
            let b = stage_texture(rf, staged, "Mt_Obj_TBox_A_02_Alb.01", style)?;
            let out = staging::rewrite(rf, &format!("Model/{chest_anim}.anim.bfres.zs"), |raw| {
                let mut bytes = raw.to_vec();
                checked_rename(&mut bytes, chest_anim, &colored_anim)?;
                checked_rename(&mut bytes, LARGE_CHEST_CLIP, &actor_name(LARGE_CHEST_CLIP, style))?;
                checked_rename(&mut bytes, "Mt_Obj_TBox_A_02_Alb.00", &a)?;
                checked_rename(&mut bytes, "Mt_Obj_TBox_A_02_Alb.01", &b)?;
                Ok(bytes)
            })?;
            staged.clone_resource(out, path);
        }
    }

    let stock_animation = format!("{old_project}.anim");
    let stock_file = format!("Model/{stock_animation}.bfres.zs");
    let animation = format!("{project}.anim");
    let animation_file = format!("Model/{animation}.bfres.zs");
    if !staged.peers.contains_key(&animation_file) && rf.has(&stock_file)? {
        let mut albedos = Vec::new();
        if flying {
            // The flying-pot material animation replaces the model's albedo as it
            // selects the original dungeon palette, so style those bindings too.
            for source in FLYING_ALBEDOS {
                albedos.push((source, stage_texture(rf, staged, source, style)?));
            }
        }
        let out = staging::rewrite(rf, &stock_file, |raw| {
            let mut bytes = raw.to_vec();
            checked_rename(&mut bytes, &stock_animation, &animation)?;
            if flying {
                checked_rename(&mut bytes, FLYING_CLIP, &actor_name(FLYING_CLIP, style))?;
            }
            for (source, target) in &albedos {
                checked_rename(&mut bytes, source, target)?;
            }
            Ok(bytes)
        })?;
        staged.clone_resource(out, animation_file);
    }
    Ok((project, new_model_name, material))
}

fn variant_project(source: &str, id: char, style: Finish) -> String {
    format!("{}{}{id}", &source[..source.len() - 2], code(style))
}

// Select the mask for the source albedo. Wooden crate and pot masks use
// normalized atlas coordinates so the same regions are painted at every mip.
fn stage_texture(rf: &mut Romfs, staged: &mut Staged, albedo: &str, style: Finish) -> Res<String> {
    let name = albedo.replacen("_A_", &format!("_{}_", code(style)), 1);
    let path = format!("Tex/{name}.bntx.zs");
    if !staged.peers.contains_key(&path) {
        let out = staging::rewrite(rf, &format!("Tex/{albedo}.bntx.zs"), |raw| {
            let mut bytes = raw.to_vec();
            if albedo.starts_with("Mt_Obj_TBox_") {
                repaint::repaint(&mut bytes, &|pixel| style.chest(pixel))?;
            } else if albedo.starts_with("Obj_TBox_") {
                repaint::repaint(&mut bytes, &|pixel| {
                    style.paint(pixel, albedo.ends_with("_Panel_Alb"))
                })?;
            } else if albedo.starts_with(POT_ALBEDO_PREFIX) {
                repaint::atlas(&mut bytes, |pixel, _, v| {
                    style.paint(pixel, (0.26..0.40).contains(&v))
                })?;
            } else if albedo == "Stone_BrokenBox_A_Alb" {
                repaint::atlas(&mut bytes, |pixel, u, v| {
                    let edge = u.min(1.0 - u).min(v.min(1.0 - v));
                    style.paint(pixel, edge < 0.08)
                })?;
            } else if albedo == WOOD_CRATE_ATLAS {
                repaint::atlas(&mut bytes, |pixel, u, v| {
                    style.paint(pixel, on_crossbeam(u, v))
                })?;
            } else {
                repaint::repaint(&mut bytes, &|pixel| style.paint(pixel, false))?;
            };
            checked_rename(&mut bytes, albedo, &name)?;
            Ok(bytes)
        })?;
        staged.clone_resource(out, path);
    }
    Ok(name)
}

fn read_entry(files: &[sarc::Entry], path: &str) -> Res<Byml> {
    let entry = sarc::get(files, path)
        .ok_or_else(|| Error::Msg(format!("breakable texture: missing packed file {path}")))?;
    Byml::parse(&entry.data)
}

fn checked_rename(bytes: &mut [u8], source: &str, target: &str) -> Res<()> {
    if rename(bytes, source, target)? == 0 {
        return Err(Error::Msg(format!(
            "breakable texture: missing asset name {source}"
        )));
    }
    Ok(())
}

// Only clone the chest actor families whose bindings are handled below.
// Invisible chests use a different model path and keep their own appearance.
fn is_chest(actor: &str) -> bool {
    let actor = actor.strip_suffix("_NoBake").unwrap_or(actor);
    matches!(
        actor,
        "Obj_TBox_A_01" | "Obj_TBox_A_02" | "Obj_TBox_A_03" | "Obj_TBox_A_04" | "Obj_TBox_A_06"
    )
}

fn albedos_of(fmdb: &str) -> Res<Vec<String>> {
    let chest: &[&str] = match fmdb {
        "Obj_TBox_A_01" | "Obj_TBox_A_01_fracture" => &["Mt_Obj_TBox_A_01_Alb"],
        "Obj_TBox_A_02" => &["Mt_Obj_TBox_A_02_Alb.00"],
        "Obj_TBox_A_03" => &["Obj_TBox_A_03_Body_Alb", "Obj_TBox_A_03_Panel_Alb"],
        _ => &[],
    };
    if !chest.is_empty() {
        return Ok(chest.iter().map(|s| s.to_string()).collect());
    }
    albedo_of(fmdb).map(|name| vec![name])
}

fn albedo_of(fmdb: &str) -> Res<String> {
    match fmdb {
        "Enemy_FlyingPot" | "Obj_Pot_A_01" | "Obj_Pot_A_fracture" => {
            Ok("Rock_Pot_A_Alb".to_string())
        }
        "Obj_BrokenBox_A_03" => Ok("Stone_BrokenBox_A_Alb".to_string()),
        "Obj_BrokenBox_A_04" | "Obj_BrokenBox_A_04_fracture" => {
            Ok("Obj_BrokenBox_A_04_Alb".to_string())
        }
        _ => fmdb
            .strip_prefix("Obj_Pot_A_")
            .map(|id| format!("Rock_Pot_A_{}_Alb", id.trim_end_matches("_fracture")))
            .ok_or_else(|| Error::Msg(format!("breakable texture: unsupported model {fmdb}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_container_assets_build_from_the_game() {
        let root = ootrr_game::test_romfs::path();
        if !root.join("Pack/ZsDic.pack.zs").is_file() {
            return;
        }
        let mut rf = Romfs::open(&root).unwrap();
        let mut staged = Staged::default();
        let finish = Finish {
            category: Category::Junk,
            colors: [Some([35, 90, 172]), Some([204, 121, 57])],
        };
        for source in [
            "Obj_Pot_A_01",
            "Obj_Pot_A_08",
            "Obj_BrokenBox_A_01",
            "Obj_BrokenBox_A_03",
            "Enemy_FlyingPot_IceCavern",
            "Obj_TBox_A_01",
            "Obj_TBox_A_02",
            "Obj_TBox_A_03",
            "Obj_TBox_A_01_NoBake",
            "Obj_TBox_A_02_NoBake",
            "Obj_TBox_A_03_NoBake",
            "Obj_TBox_A_04",
            "Obj_TBox_A_06",
            "Obj_TBox_A_06_NoBake",
        ] {
            stage_variant(
                &mut rf,
                &mut staged,
                source,
                &actor_name(source, finish),
                finish,
                &[],
            )
            .unwrap_or_else(|e| panic!("{source}: {e}"));
        }
        // Check actual resource bindings as a successful asset build alone
        // cannot catch a large chest that still preloads the stock animation.
        let load = |rf: &mut Romfs, path: &str| {
            let out = staged.outputs.iter().find(|out| out.path == path).unwrap_or_else(|| panic!("missing {path}"));
            rf.zs.decompress(&out.z).unwrap()
        };
        for source in ["Obj_TBox_A_02", "Obj_TBox_A_02_NoBake", "Enemy_FlyingPot_IceCavern"] {
            let actor = actor_name(source, finish);
            let pack = sarc::parse(&load(&mut rf, &format!("Pack/Actor/{actor}.pack.zs"))).unwrap();
            let (animation, clip) = if is_chest(source) {
                (LARGE_CHEST_ANIM, LARGE_CHEST_CLIP)
            } else {
                (FLYING, FLYING_CLIP)
            };
            let project = actor_name(animation, finish);
            let clip = actor_name(clip, finish);
            if is_chest(source) {
                let params = read_entry(&pack, &format!("Component/AnimationParam/{actor}.engine__component__AnimationParam.bgyml")).unwrap();
                let resources = params.root.get("AnimationResources").unwrap().as_arr().unwrap();
                assert!(resources.iter().any(|r| value(r, "ModelProjectName").ok() == Some(project.as_str())));
            }
            let model = read_entry(&pack, &format!("Component/ModelInfo/{actor}.engine__component__ModelInfo.bgyml")).unwrap();
            let variants = model.root.get(rows::VARIATION).unwrap().as_arr().unwrap();
            assert!(variants.iter().all(|v| value(v, "Fmab").unwrap().ends_with(&format!("/{clip}.fmab"))));
            let raw = load(&mut rf, &format!("Model/{project}.anim.bfres.zs"));
            assert!(raw.windows(clip.len()).any(|b| b == clip.as_bytes()));
            if is_chest(source) {
                for frame in ["00", "01"] {
                    let texture = format!("Mt_Obj_TBox_J_02_Alb.{frame}");
                    assert!(raw.windows(texture.len()).any(|b| b == texture.as_bytes()));
                }
            }
        }
        let _ = load(&mut rf, "Model/Obj_PotJ8.Obj_Pot_J_08.bfres.zs");
        // The unpainted junk twin has private gameplay parameters and uses the
        // exact stock project and mesh, so there is no gold albedo to load.
        let mut unpainted = Staged::default();
        let junk = Finish { category: Category::Junk, colors: [None, None] };
        let actor = styled_actor_name("Obj_Pot_A_02", junk, true);
        let deaths = twin::pack::deaths(&mut rf).unwrap();
        let (project, fmdb, _) = stage_variant(&mut rf, &mut unpainted, "Obj_Pot_A_02", &actor, junk, &deaths).unwrap();
        assert_eq!((project.as_str(), fmdb.as_str()), ("Obj_Pot_A", "Obj_Pot_A_02"));
        assert_eq!(unpainted.outputs.len(), 1);
        let pack = sarc::parse(&rf.zs.decompress(&unpainted.outputs[0].z).unwrap()).unwrap();
        let params = read_entry(&pack, &format!("Actor/{actor}.engine__actor__ActorParam.bgyml")).unwrap();
        assert_eq!(value(params.root.get("Components").unwrap(), twin::pack::SETTING).unwrap(), twin::pack::ALWAYS);

        let mut table = rsizetable::load(&mut rf).unwrap();
        staged.grow(&mut rf, &mut table).unwrap();
        for out in &staged.outputs {
            assert!(table.get(&out.path).is_some(), "{}", out.path);
        }
    }
}
