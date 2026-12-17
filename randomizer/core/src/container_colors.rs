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

#[derive(Default)]
pub struct Staged {
    pub outputs: Vec<Out>,
    pub count: usize,
    pub skipped_textures: usize,
    peers: BTreeMap<String, (String, usize, usize)>,
}

impl Staged {
    fn clone_resource(&mut self, mut out: Out, path: String) {
        self.peers
            .insert(path.clone(), (out.path, out.old, out.new));
        out.path = path;
        self.outputs.push(out);
    }

    pub fn grow(&self, rf: &mut Romfs, table: &mut Rst) -> Res<usize> {
        let mut count: usize = 0;
        for (name, (source, old, new)) in &self.peers {
            if let Some(size) = table.get(source) {
                let delta: u64 =
                    rsizetable::align(*new as u64).saturating_sub(rsizetable::align(*old as u64));
                let size: u32 = u32::try_from(u64::from(size) + delta)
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
    fn get(picks: &crate::colors::Picks, group: &str, category: Category) -> Option<Self> {
        let colors: [Option<[u8; 3]>; 2] =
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

    fn paint(self, pixel: [u8; 3], accent: bool) -> [u8; 3] {
        let Some(rgb) = self.colors[usize::from(accent)] else {
            return pixel;
        };
        let light: f32 = crate::tex::shift::luma(pixel.map(|v| f32::from(v) / 255.0));
        rgb.map(|channel| (f32::from(channel) * (0.35 + 1.10 * light)).min(255.0) as u8)
    }

    fn chest(self, pixel: [u8; 3]) -> [u8; 3] {
        let [r, _, b]: [u8; 3] = pixel;
        let wood: f32 = ((f32::from(r.saturating_sub(b)) - 26.0) / 36.0).clamp(0.0, 1.0);
        let a: [u8; 3] = self.paint(pixel, false);
        let b: [u8; 3] = self.paint(pixel, true);
        std::array::from_fn(|i| (wood * f32::from(a[i]) + (1.0 - wood) * f32::from(b[i])) as u8)
    }
}

const POT_ALBEDO_PREFIX: &str = "Rock_Pot_A_";
const WOOD_CRATE_ATLAS: &str = "Obj_BrokenBox_A_04_Alb";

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
    let (x, y): (f32, f32) = (u * 512.0, v * 512.0);
    CROSSBEAM_ISLANDS.iter().any(|polygon| {
        polygon
            .iter()
            .zip(polygon.iter().cycle().skip(1))
            .all(|(&(ax, ay), &(bx, by))| (bx - ax) * (y - ay) - (by - ay) * (x - ax) >= 0.0)
    })
}

fn value<'a>(node: &'a Node, key: &str) -> Res<&'a str> {
    node.get(key)
        .and_then(Node::as_str)
        .ok_or_else(|| Error::Msg(format!("breakable texture: missing {key}")))
}

fn actor_name(source: &str, style: Finish) -> String {
    if source.starts_with(FLYING) {
        source.replacen(FLYING, &format!("Enemy_Flyin{}Pot", style.category.code()), 1)
    } else {
        source.replacen("_A_", &format!("_{}_", style.category.code()), 1)
    }
}

fn remap_material_animation(node: &mut Node, project: &str, clip: &str, style: Finish) {
    let new_project: String = actor_name(project, style);
    let new_clip: String = actor_name(clip, style);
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
    let mut maps: BTreeMap<&str, BTreeMap<u64, (Option<Kind>, Finish)>> = BTreeMap::new();
    let pot_palette: bool = Category::ALL.into_iter().any(|category| {
        [false, true].into_iter().any(|accent| picks.contains_key(&part_id("pot", category, accent)))
    });
    let twin_by_location: BTreeMap<(&str, u64), &twin::Spot> = twins
        .spots
        .iter()
        .map(|spot| ((spot.file.as_str(), spot.hash), spot))
        .collect();
    if pot_palette {
        let original: Finish = Finish { category: Category::Junk, colors: [None, None] };
        for spot in &twins.spots {
            if Kind::Pot.gyaml(spot.kind.from) {
                maps.entry(spot.file.as_str()).or_default()
                    .insert(spot.hash, (Some(Kind::Pot), original));
            }
        }
    }
    for target in targets {
        let group: &str = match target.kind {
            Kind::Pot | Kind::Flying => "pot",
            Kind::Crate => "crate",
            _ => continue,
        };
        let Some(item) = data.item(&target.item) else {
            continue;
        };
        let major: bool = data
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
        let major: bool = chest_size::major(item, &chest_size::at(loc), ctx);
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
    let mut staged: Staged = Staged::default();
    let mut variants: BTreeSet<(String, Finish, bool)> = BTreeSet::new();
    let work: std::path::PathBuf = work.to_path_buf();
    for (file, targets) in maps {
        let raw: Vec<u8> = staging::banc_raw(rf, file, Some(&work))?;
        let mut byml: Byml = Byml::parse(&raw)?;
        let actors: &mut Vec<Node> = byml
            .root
            .get_mut("Actors")
            .and_then(Node::as_arr_mut)
            .ok_or(Error::Format("breakable texture: stage has no actors"))?;
        let targets: BTreeMap<u64, (Option<Kind>, Finish, Option<&twin::Spot>)> = targets
            .into_iter()
            .map(|(hash, (kind, style))| {
                let twin: Option<&twin::Spot> = twin_by_location.get(&(file, hash)).copied();
                (twin.map_or(hash, |spot| spot.twin), (kind, style, twin))
            })
            .collect();
        let before: usize = staged.count;
        for actor in actors {
            let Some((kind, style, twin)) =
                hash_of(actor).and_then(|hash| targets.get(&hash)).copied()
            else {
                continue;
            };
            let source: &str = value(actor, "Gyaml")?;
            let stock: &str = twin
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

    let mut rows_to_clone = Vec::new();
    let deaths: Vec<sarc::Entry> = if variants.iter().any(|(_, _, twin)| *twin) {
        twin::pack::deaths(rf)?
    } else {
        Vec::new()
    };
    for (source, style, is_twin) in variants {
        let actor: String = styled_actor_name(&source, style, is_twin);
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
            let mut byml: Byml = Byml::parse(raw)?;
            for (source, actor, project, fmdb, is_twin, style, material) in &rows_to_clone {
                if rows::find(&byml, actor).is_some() {
                    return Err(Error::Msg(format!("container texture: actor {actor} already exists in {table}")));
                }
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
                    let original: String = value(&row, "ModelProjectName")?.to_string();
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
        let mut table: Table = Table::parse(raw)?;
        for (source, actor, ..) in &rows_to_clone {
            let tags: Vec<String> = table.tags_of(source);
            if !tags.is_empty() {
                table.insert(actor, &tags)?;
            }
        }
        table.write()
    })?;
    Ok(staged)
}

fn styled_actor_name(source: &str, style: Finish, is_twin: bool) -> String {
    let name: String = actor_name(source, style);
    if is_twin && style.colors == [None, None] {
        return format!("{source}_ClayTwin");
    }
    if is_twin {
        format!("{name}_Twin")
    } else {
        name
    }
}

fn require_unused_asset(rf: &Romfs, path: &str) -> Res<()> {
    if rf.has(path)? {
        return Err(Error::Msg(format!("container texture: asset {path} already exists in RomFS")));
    }
    Ok(())
}

fn stage_variant(
    rf: &mut Romfs,
    staged: &mut Staged,
    source: &str,
    actor: &str,
    style: Finish,
    deaths: &[sarc::Entry],
) -> Res<(String, String, Option<(&'static str, &'static str)>)> {
    let pack = |name: &str| format!("Pack/Actor/{name}.pack.zs");
    let target: String = pack(actor);
    require_unused_asset(rf, &target)?;
    if staged.peers.contains_key(&target) {
        return Err(Error::Msg(format!("container texture: actor pack {target} was generated twice")));
    }
    let actor_param = |name| format!("Actor/{name}.engine__actor__ActorParam.bgyml");
    let original: String = actor_param(source);
    let raw: Vec<u8> = rf.read_zs(&pack(source))?;
    let mut files: Vec<sarc::Entry> = sarc::parse(&raw)?;
    let original_entry: &sarc::Entry = sarc::get(&files, &original)
        .ok_or(Error::Format("breakable texture: missing actor parameters"))?;
    let mut root: Byml = Byml::parse(&original_entry.data)?;
    let components: &mut Node = root
        .root
        .get_mut("Components")
        .ok_or(Error::Format("breakable texture: missing actor components"))?;

    let chest: bool = is_chest(source);
    let model_path: String = components
        .get("ModelInfoRef")
        .and_then(Node::as_str)
        .or_else(|| {
            chest.then_some("?Component/ModelInfo/Obj_TBox_A_01.engine__component__ModelInfo.bgyml")
        })
        .ok_or(Error::Format("container texture: missing ModelInfoRef"))?
        .trim_start_matches('?')
        .to_string();
    let flying: bool = source.starts_with(FLYING);
    let mut model: Byml = read_entry(&files, &model_path)?;
    if chest && model.root.get("ModelProjectName").is_none() {
        let parent: &str = value(&model.root, "$parent")?;
        let packed: &str = parent
            .strip_prefix("Work/")
            .and_then(|v| v.strip_suffix(".gyml"))
            .ok_or(Error::Format("container texture: invalid ModelInfo parent"))?;
        model = read_entry(&files, &format!("{packed}.bgyml"))?;
    }
    let binding: Byml = if flying {
        read_entry(&files, FLYING_MODEL)?
    } else {
        model.clone()
    };
    let old_project: String = value(&binding.root, "ModelProjectName")?.to_string();
    let model_name: String = binding
        .root
        .get("FmdbName")
        .and_then(Node::as_str)
        .unwrap_or(&old_project)
        .to_string();
    let painted: bool = style.colors.iter().any(Option::is_some);
    let project: String = if !painted {
        old_project.clone()
    } else if flying {
        format!("Enemy_Flyin{}Pot", style.category.code())
    } else if chest {
        let mut name: String = actor_name(&old_project, style);
        if old_project == "Obj_TBox_A" {
            name = format!("Obj_TBox_{}", style.category.code());
        }
        name
    } else {
        variant_project(&old_project, model_suffix(source)?, style)?
    };
    let material: Option<(&str, &str)> = material_animation(&model_name);
    if let Some((anim, clip)) = material {
        remap_material_animation(&mut model.root, anim, clip, style);
    }
    if model_name == "Obj_TBox_A_02" {
        let file: String = format!("Component/AnimationParam/{model_name}.engine__component__AnimationParam.bgyml");
        let mut params: Byml = read_entry(&files, &file)?;
        remap_animation_resource(&mut params.root, LARGE_CHEST_ANIM, &actor_name(LARGE_CHEST_ANIM, style));
        remap_animation_resource(&mut params.root, &old_project, &project);
        let new_file: String = format!("Component/AnimationParam/{actor}.engine__component__AnimationParam.bgyml");
        let bytes: Vec<u8> = params.write()?;
        let old_len: usize = sarc::get(&files, &file).ok_or(Error::Format("container texture: missing source animation parameters"))?.data.len();
        staged.peers.insert(new_file.clone(), (file, old_len, bytes.len()));
        components.set("AnimationRef", Node::Str(format!("?{new_file}")));
        sarc::set(&mut files, &new_file, bytes);
    }
    let destruction_path: Option<String> = match components.get("DestructionRef").and_then(Node::as_str) {
        Some(path) => Some(path.trim_start_matches('?').to_string()),
        None if source == "Obj_BrokenBox_A_03" => Some(
            "Destruction/Obj_BrokenBox_A_01.engine__component__DestructionParam.bgyml".to_string(),
        ),
        None => None,
    };
    let rename_model = |name: &str| {
        if painted { actor_name(name, style) } else { name.to_string() }
    };
    let new_model_name: String = rename_model(&model_name);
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
        let params: Byml = read_entry(&files, &path)?;
        let old: String = value(&params.root, "ModelProjectName")?.to_string();
        let fmdb: String = value(&params.root, "FmdbName")?.to_string();
        let new_project: String = if flying {
            variant_project(&old, model_suffix(fmdb.trim_end_matches("_fracture"))?, style)?
        } else {
            project.clone()
        };
        let new_fmdb: String = rename_model(&fmdb);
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
        let new_file: String = format!("{folder}/{actor}.engine__component__{suffix}.bgyml");
        params
            .root
            .set("ModelProjectName", Node::Str(model_project.clone()));
        params.root.set("FmdbName", Node::Str(new_name.clone()));
        let bytes: Vec<u8> = params.write()?;
        let old_len: usize = sarc::get(&files, file).ok_or(Error::Format("container texture: missing source model parameters"))?.data.len();
        staged
            .peers
            .insert(new_file.clone(), (file.clone(), old_len, bytes.len()));
        components.set(*key, Node::Str(format!("?{new_file}")));
        sarc::set(&mut files, &new_file, bytes);
    }
    components.remove("BancPrimitiveModelComponentRef");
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
    let bytes: Vec<u8> = root.write()?;
    let new_param: String = actor_param(actor);
    let entry: &mut sarc::Entry = files
        .iter_mut()
        .find(|entry| entry.name == original)
        .ok_or(Error::Format("container texture: missing source actor parameters"))?;
    staged
        .peers
        .insert(new_param.clone(), (original, entry.data.len(), bytes.len()));
    entry.name = new_param;
    entry.data = bytes;
    let out: Out = staging::rewrite(rf, &pack(source), |_| sarc::write(&files))?;
    staged.clone_resource(out, target);
    if !painted {
        return Ok((project, new_model_name, None));
    }

    for (_, _, _, _, _, source_project, target_project, fmdb, new_fmdb) in &models {
        let old_resource: String = format!("{source_project}.{fmdb}");
        let resource: String = format!("{target_project}.{new_fmdb}");
        let path: String = format!("Model/{resource}.bfres.zs");
        if staged.peers.contains_key(&path) {
            continue;
        }
        let albedos: Vec<(String, String)> = albedos_of(fmdb)?
            .into_iter()
            .map(|name| {
                let target: String = stage_texture(rf, staged, &name, style)?;
                Ok((name, target))
            })
            .collect::<Res<Vec<_>>>()?;
        let out: Out = staging::rewrite(rf, &format!("Model/{old_resource}.bfres.zs"), |raw| {
            let mut bytes: Vec<u8> = raw.to_vec();
            checked_rename(&mut bytes, &old_resource, &resource)?;
            if fmdb != new_fmdb {
                let length: char = char::from(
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
    if model_name == "Obj_TBox_A_02" {
        let chest_anim: &str = LARGE_CHEST_ANIM;
        let colored_anim: String = actor_name(chest_anim, style);
        let path: String = format!("Model/{colored_anim}.anim.bfres.zs");
        if !staged.peers.contains_key(&path) {
            let a: String = stage_texture(rf, staged, "Mt_Obj_TBox_A_02_Alb.00", style)?;
            let b: String = stage_texture(rf, staged, "Mt_Obj_TBox_A_02_Alb.01", style)?;
            let out: Out = staging::rewrite(rf, &format!("Model/{chest_anim}.anim.bfres.zs"), |raw| {
                let mut bytes: Vec<u8> = raw.to_vec();
                checked_rename(&mut bytes, chest_anim, &colored_anim)?;
                checked_rename(&mut bytes, LARGE_CHEST_CLIP, &actor_name(LARGE_CHEST_CLIP, style))?;
                checked_rename(&mut bytes, "Mt_Obj_TBox_A_02_Alb.00", &a)?;
                checked_rename(&mut bytes, "Mt_Obj_TBox_A_02_Alb.01", &b)?;
                Ok(bytes)
            })?;
            staged.clone_resource(out, path);
        }
    }

    let stock_animation: String = format!("{old_project}.anim");
    let stock_file: String = format!("Model/{stock_animation}.bfres.zs");
    let animation: String = format!("{project}.anim");
    let animation_file: String = format!("Model/{animation}.bfres.zs");
    if !staged.peers.contains_key(&animation_file) && rf.has(&stock_file)? {
        let mut albedos: Vec<(&str, String)> = Vec::new();
        if flying {
            for source in FLYING_ALBEDOS {
                albedos.push((source, stage_texture(rf, staged, source, style)?));
            }
        }
        let out: Out = staging::rewrite(rf, &stock_file, |raw| {
            let mut bytes: Vec<u8> = raw.to_vec();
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

fn model_suffix(source: &str) -> Res<char> {
    source.chars().next_back()
        .filter(|_| source.is_ascii())
        .ok_or_else(|| Error::Msg(format!("container texture: invalid model suffix in {source:?}")))
}

fn variant_project(source: &str, id: char, style: Finish) -> Res<String> {
    let stem: &str = source.len().checked_sub(2)
        .and_then(|at| source.split_at_checked(at))
        .filter(|_| source.is_ascii())
        .map(|(stem, _)| stem)
        .ok_or_else(|| Error::Msg(format!("container texture: invalid model project {source:?}")))?;
    Ok(format!("{stem}{}{id}", style.category.code()))
}

fn stage_texture(rf: &mut Romfs, staged: &mut Staged, albedo: &str, style: Finish) -> Res<String> {
    let name: String = albedo.replacen("_A_", &format!("_{}_", style.category.code()), 1);
    let path: String = format!("Tex/{name}.bntx.zs");
    let source: String = format!("Tex/{albedo}.bntx.zs");
    if let Some((peer, _, _)) = staged.peers.get(&path) {
        if peer != &source {
            return Err(Error::Msg(format!("container texture: {peer} and {source} both generate {path}")));
        }
    } else {
        require_unused_asset(rf, &path)?;
        let out: Out = staging::rewrite(rf, &source, |raw| {
            let mut bytes: Vec<u8> = raw.to_vec();
            let count: repaint::Count = if albedo.starts_with("Mt_Obj_TBox_") {
                repaint::repaint(&mut bytes, &|pixel| style.chest(pixel))?
            } else if albedo.starts_with("Obj_TBox_") {
                repaint::repaint(&mut bytes, &|pixel| {
                    style.paint(pixel, albedo.ends_with("_Panel_Alb"))
                })?
            } else if albedo.starts_with(POT_ALBEDO_PREFIX) {
                repaint::atlas(&mut bytes, |pixel, _, v| {
                    style.paint(pixel, (0.26..0.40).contains(&v))
                })?
            } else if albedo == "Stone_BrokenBox_A_Alb" {
                repaint::atlas(&mut bytes, |pixel, u, v| {
                    let edge: f32 = u.min(1.0 - u).min(v.min(1.0 - v));
                    style.paint(pixel, edge < 0.08)
                })?
            } else if albedo == WOOD_CRATE_ATLAS {
                repaint::atlas(&mut bytes, |pixel, u, v| {
                    style.paint(pixel, on_crossbeam(u, v))
                })?
            } else {
                repaint::repaint(&mut bytes, &|pixel| style.paint(pixel, false))?
            };
            staged.skipped_textures += count.skipped_textures;
            checked_rename(&mut bytes, albedo, &name)?;
            Ok(bytes)
        })?;
        staged.clone_resource(out, path);
    }
    Ok(name)
}

fn read_entry(files: &[sarc::Entry], path: &str) -> Res<Byml> {
    let entry: &sarc::Entry = sarc::get(files, path)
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

fn is_chest(actor: &str) -> bool {
    let actor: &str = actor.strip_suffix("_NoBake").unwrap_or(actor);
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
    fn categories_prioritize_specific_rewards_before_major_status() {
        for (name, kind, major, want) in [
            ("Heart Container", "Item", true, Category::Heart),
            ("Piece of Heart (Treasure Chest Game)", "Item", true, Category::Piece),
            ("Gold Skulltula Token", "Token", true, Category::Skull),
            ("Small Key", "SmallKey", true, Category::SmallKey),
            ("Key Ring", "SmallKeyRing", false, Category::SmallKey),
            ("Boss Key", "BossKey", true, Category::BossKey),
            ("Ganon Boss Key", "GanonBossKey", true, Category::BossKey),
            ("Boomerang", "Item", true, Category::Major),
            ("Rupee (1)", "Item", false, Category::Junk),
        ] {
            let item: crate::slice::data::Item = crate::slice::data::Item {
                name: name.into(), kind: kind.into(), adv: major, actor: None,
                conf: String::new(), dungeon: None, tiers: Vec::new(), world: Vec::new(),
            };
            assert_eq!(category(&item, major), want, "{name}");
        }
    }

    #[test]
    fn finish_clamps_highlights_and_blends_between_chest_tones() {
        let finish: Finish = Finish {
            category: Category::Major, colors: [Some([255, 0, 0]), Some([0, 0, 255])],
        };
        assert_eq!(finish.paint([255; 3], false), [255, 0, 0]);
        assert_eq!(finish.paint([0; 3], false), [89, 0, 0]);
        for pixel in [[0; 3], [255; 3], [26, 0, 0], [0, 0, 255]] {
            assert_eq!(finish.chest(pixel), finish.paint(pixel, true));
        }
        for pixel in [[62, 0, 0], [255, 0, 0]] {
            assert_eq!(finish.chest(pixel), finish.paint(pixel, false));
        }
        let pixel: [u8; 3] = [44, 0, 0];
        let [red, green, blue] = finish.chest(pixel);
        assert_eq!([red, green, blue], [finish.paint(pixel, false)[0] / 2, 0, finish.paint(pixel, true)[2] / 2]);
    }

    #[test]
    fn invalid_project_and_model_suffixes_return_errors() {
        let finish: Finish = Finish { category: Category::Major, colors: [None, None] };
        for name in ["", "A", "Aé", "é1"] {
            assert!(matches!(variant_project(name, '1', finish), Err(Error::Msg(_))));
        }
        for name in ["", "Obj_Pot_é", "Obj_Pot_２"] {
            assert!(matches!(model_suffix(name), Err(Error::Msg(_))));
        }
        assert_eq!(model_suffix("Obj_Pot_A_X").unwrap(), 'X');
        assert_eq!(variant_project("Obj_PotA1", '8', finish).unwrap(), "Obj_PotM8");
    }

    #[test]
    fn custom_container_assets_build_from_the_game() {
        let root: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !root.join("Pack/ZsDic.pack.zs").is_file() {
            eprintln!("Skipping container asset and collision checks. Set OOTRR_ROMFS to the extracted game folder.");
            return;
        }
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        for path in ["Pack/Actor/Obj_Pot_A_01.pack.zs", "Tex/Rock_Pot_A_Alb.bntx.zs"] {
            assert!(matches!(require_unused_asset(&rf, path), Err(Error::Msg(m)) if m.contains(path)));
        }
        let mut staged: Staged = Staged::default();
        let finish: Finish = Finish {
            category: Category::Junk,
            colors: [Some([35, 90, 172]), Some([204, 121, 57])],
        };
        for category in Category::ALL {
            let finish: Finish = Finish { category, ..finish };
            for source in [
                "Obj_Pot_A_01",
                "Obj_Pot_A_08",
                "Obj_BrokenBox_A_01",
                "Obj_BrokenBox_A_03",
                "Enemy_FlyingPot_IceCavern",
                "Enemy_FlyingPot_ShadowTemple",
                "Enemy_FlyingPot_SpiritTemple",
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
        }
        let load = |rf: &mut Romfs, path: &str| {
            let out: &Out = staged.outputs.iter().find(|out| out.path == path).unwrap_or_else(|| panic!("missing {path}"));
            rf.zs.decompress(&out.z).unwrap()
        };
        for source in ["Obj_TBox_A_02", "Obj_TBox_A_02_NoBake", "Enemy_FlyingPot_IceCavern"] {
            let actor: String = actor_name(source, finish);
            let pack: Vec<sarc::Entry> = sarc::parse(&load(&mut rf, &format!("Pack/Actor/{actor}.pack.zs"))).unwrap();
            let (animation, clip): (&str, &str) = if is_chest(source) {
                (LARGE_CHEST_ANIM, LARGE_CHEST_CLIP)
            } else {
                (FLYING, FLYING_CLIP)
            };
            let project: String = actor_name(animation, finish);
            let clip: String = actor_name(clip, finish);
            if is_chest(source) {
                let params: Byml = read_entry(&pack, &format!("Component/AnimationParam/{actor}.engine__component__AnimationParam.bgyml")).unwrap();
                let resources: &[Node] = params.root.get("AnimationResources").unwrap().as_arr().unwrap();
                assert!(resources.iter().any(|r| value(r, "ModelProjectName").ok() == Some(project.as_str())));
            }
            let model: Byml = read_entry(&pack, &format!("Component/ModelInfo/{actor}.engine__component__ModelInfo.bgyml")).unwrap();
            let variants: &[Node] = model.root.get(rows::VARIATION).unwrap().as_arr().unwrap();
            assert!(variants.iter().all(|v| value(v, "Fmab").unwrap().ends_with(&format!("/{clip}.fmab"))));
            let raw: Vec<u8> = load(&mut rf, &format!("Model/{project}.anim.bfres.zs"));
            assert!(raw.windows(clip.len()).any(|b| b == clip.as_bytes()));
            if is_chest(source) {
                for frame in ["00", "01"] {
                    let texture: String = format!("Mt_Obj_TBox_J_02_Alb.{frame}");
                    assert!(raw.windows(texture.len()).any(|b| b == texture.as_bytes()));
                }
            }
        }
        let _ = load(&mut rf, "Model/Obj_PotJ8.Obj_Pot_J_08.bfres.zs");
        let mut unpainted: Staged = Staged::default();
        let junk: Finish = Finish { category: Category::Junk, colors: [None, None] };
        let actor: String = styled_actor_name("Obj_Pot_A_02", junk, true);
        let deaths: Vec<sarc::Entry> = twin::pack::deaths(&mut rf).unwrap();
        let (project, fmdb, _) = stage_variant(&mut rf, &mut unpainted, "Obj_Pot_A_02", &actor, junk, &deaths).unwrap();
        assert_eq!((project.as_str(), fmdb.as_str()), ("Obj_Pot_A", "Obj_Pot_A_02"));
        assert_eq!(unpainted.outputs.len(), 1);
        let pack: Vec<sarc::Entry> = sarc::parse(&rf.zs.decompress(&unpainted.outputs[0].z).unwrap()).unwrap();
        let params: Byml = read_entry(&pack, &format!("Actor/{actor}.engine__actor__ActorParam.bgyml")).unwrap();
        assert_eq!(value(params.root.get("Components").unwrap(), twin::pack::SETTING).unwrap(), twin::pack::ALWAYS);

        let mut table: Rst = rsizetable::load(&mut rf).unwrap();
        staged.grow(&mut rf, &mut table).unwrap();
        for out in &staged.outputs {
            assert!(table.get(&out.path).is_some(), "{}", out.path);
        }
    }
}
