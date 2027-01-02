use std::collections::{BTreeMap as BM, BTreeSet as BS};

use ootrr_core::error::{Error as E, Res};
use ootrr_core::json::Json;
use ootrr_core::bfres::{self, BonePose, WorldPose};

use crate::check_actor::{model_file, read_dec};
use crate::cli::{Ask, No, Said, Shelf, said_code};
use crate::library::Library;
use crate::opts::Opts;

const ANGLE_WARN_DEG: f32 = 15.0;
const POS_WARN_M: f32 = 0.25;
const CLOTH_PREFIXES: [&str; 4] = ["Ph_Skirt", "Ph_Ribbon", "Ph_Cloth", "Cloth_"];
const DEFAULT_COMPARE: [&str; 6] = ["Root", "Skl_Root", "Spine_1", "Spine_2", "Head", "PlayerRide"];

#[derive(Clone, Debug, PartialEq)]
pub struct BoneDiff {
    pub base_bone: String,
    pub donor_bone: String,
    pub pos_delta_m: f32,
    pub angle_deg: f32,
    pub euler_deg: [f32; 3],
    pub remapped: bool,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClothReport {
    pub count: usize,
    pub by_prefix: BM<String, usize>,
    pub bones: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RetargetReport {
    pub base_model: String,
    pub donor_model: String,
    pub base_bone_count: usize,
    pub donor_bone_count: usize,
    pub shared_bone_count: usize,
    pub missing_in_donor: Vec<String>,
    pub diffs: Vec<BoneDiff>,
    pub cloth: ClothReport,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
}

pub fn cloth_bones(bs: &[BonePose]) -> ClothReport {
    let mut by_prefix: BM<String, usize> = BM::new();
    let mut bones: Vec<String> = Vec::new();
    for b in bs {
        if let Some(pfx) = CLOTH_PREFIXES.iter().find(|p| b.name.starts_with(*p)) {
            *by_prefix.entry((*pfx).to_string()).or_insert(0) += 1;
            bones.push(b.name.clone());
        }
    }
    ClothReport { count: bones.len(), by_prefix, bones }
}

pub fn parse_bone_maps(raw: &[String]) -> Res<Vec<(String, String)>> {
    let mut out: Vec<(String, String)> = Vec::new();
    for item in raw {
        let Some((old_b, new_b)) = item.split_once('=') else {
            return Err(E::Msg(format!("check-retarget: --bone-map must be OldBone=NewBone, not {item}")));
        };
        let old_t: &str = old_b.trim();
        let new_t: &str = new_b.trim();
        if old_t.is_empty() || new_t.is_empty() {
            return Err(E::Msg(format!("check-retarget: empty bone name in --bone-map {item}")));
        }
        out.push((old_t.to_string(), new_t.to_string()));
    }
    Ok(out)
}

fn round3(v: f32) -> f64 {
    ((v as f64) * 1000.0).round() / 1000.0
}

pub fn compare_skeletons(
    base_model: &str,
    base_bones: &[BonePose],
    donor_model: &str,
    donor_bones: &[BonePose],
    bone_maps: &[(String, String)],
) -> RetargetReport {
    let base_wp: Vec<WorldPose> = bfres::world_poses(base_bones);
    let donor_wp: Vec<WorldPose> = bfres::world_poses(donor_bones);
    let base_idx: BM<&str, usize> = base_bones.iter().enumerate().map(|(i, b)| (b.name.as_str(), i)).collect();
    let donor_idx: BM<&str, usize> = donor_bones.iter().enumerate().map(|(i, b)| (b.name.as_str(), i)).collect();
    let donor_set: BS<&str> = donor_bones.iter().map(|b| b.name.as_str()).collect();
    let mut shared_bone_count: usize = 0;
    let mut missing_in_donor: Vec<String> = Vec::new();
    for b in base_bones {
        if donor_set.contains(b.name.as_str()) {
            shared_bone_count += 1;
        } else {
            missing_in_donor.push(b.name.clone());
        }
    }

    let mut pairs: Vec<(String, String)> = bone_maps.to_vec();
    if pairs.is_empty() {
        for &k in &DEFAULT_COMPARE {
            if base_idx.contains_key(k) && donor_idx.contains_key(k) {
                pairs.push((k.to_string(), k.to_string()));
            }
        }
    }

    let mut diffs: Vec<BoneDiff> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut errors: Vec<String> = Vec::new();

    for (old_b, new_b) in pairs {
        let Some(&bi) = base_idx.get(old_b.as_str()) else {
            errors.push(format!("base model {base_model} has no bone '{old_b}'"));
            continue;
        };
        let Some(&di) = donor_idx.get(new_b.as_str()) else {
            errors.push(format!("donor model {donor_model} has no bone '{new_b}'"));
            continue;
        };
        let bp: &WorldPose = &base_wp[bi];
        let dp: &WorldPose = &donor_wp[di];
        let dx: f32 = dp.pos[0] - bp.pos[0];
        let dy: f32 = dp.pos[1] - bp.pos[1];
        let dz: f32 = dp.pos[2] - bp.pos[2];
        let pos_delta_m: f32 = (dx * dx + dy * dy + dz * dz).sqrt();
        let angle_deg: f32 = bfres::quat_angle_deg(bp.quat, dp.quat);
        let euler_deg: [f32; 3] = bfres::rel_euler_deg(bp.quat, dp.quat);
        let remapped: bool = old_b != new_b;
        let mut bwarns: Vec<String> = Vec::new();
        if angle_deg > ANGLE_WARN_DEG {
            bwarns.push(format!("bone {old_b}->{new_b} rotation delta {:.1} deg exceeds {:.0} deg", angle_deg, ANGLE_WARN_DEG));
        }
        if pos_delta_m > POS_WARN_M {
            bwarns.push(format!("bone {old_b}->{new_b} position delta {:.3} m exceeds {:.2} m", pos_delta_m, POS_WARN_M));
        }
        if remapped {
            bwarns.push(format!("bone {old_b} remapped to {new_b}: {new_b} will not receive {old_b}'s animation tracks"));
        }
        warnings.extend(bwarns.iter().cloned());
        diffs.push(BoneDiff { base_bone: old_b, donor_bone: new_b, pos_delta_m, angle_deg, euler_deg, remapped, warnings: bwarns });
    }

    let cloth: ClothReport = cloth_bones(donor_bones);
    if cloth.count > 0 {
        let parts: Vec<String> = cloth.by_prefix.iter().map(|(k, v)| format!("{k}={v}")).collect();
        warnings.push(format!("donor {donor_model} has {} cloth/skirt physics bones ({})", cloth.count, parts.join(", ")));
    }

    RetargetReport {
        base_model: base_model.to_string(),
        donor_model: donor_model.to_string(),
        base_bone_count: base_bones.len(),
        donor_bone_count: donor_bones.len(),
        shared_bone_count,
        missing_in_donor,
        diffs,
        cloth,
        warnings,
        errors,
    }
}

fn resolve_model_path(lib: &mut Library, name: &str, mi: Option<usize>) -> Res<String> {
    if name.ends_with(".bfres.zs") {
        return Ok(if name.starts_with("Model/") { name.to_string() } else { format!("Model/{name}") });
    }
    if let Ok(Ok(p)) = model_file(lib, name, mi) {
        return Ok(p);
    }
    let direct: String = format!("Model/{name}.{name}.bfres.zs");
    if read_dec(lib, &direct, mi)?.is_some() {
        return Ok(direct);
    }
    Err(E::Msg(format!("check-retarget: cannot find model for '{name}'")))
}

fn load_bones(lib: &mut Library, name: &str, mi: Option<usize>) -> Res<(String, Vec<BonePose>)> {
    let path: String = resolve_model_path(lib, name, mi)?;
    let Some(raw) = read_dec(lib, &path, mi)? else {
        return Err(E::Msg(format!("check-retarget: missing model file {path}")));
    };
    let bs: Vec<BonePose> = bfres::bones(&raw)?;
    Ok((path, bs))
}

fn report_json(r: &RetargetReport) -> Json {
    let diffs: Vec<Json> = r
        .diffs
        .iter()
        .map(|d| {
            Json::obj()
                .with("base_bone", d.base_bone.as_str().into())
                .with("donor_bone", d.donor_bone.as_str().into())
                .with("pos_delta_m", Json::Num(round3(d.pos_delta_m)))
                .with("angle_deg", Json::Num(round3(d.angle_deg)))
                .with("euler_deg", Json::Arr(vec![Json::Num(round3(d.euler_deg[0])), Json::Num(round3(d.euler_deg[1])), Json::Num(round3(d.euler_deg[2]))]))
                .with("remapped", d.remapped.into())
                .with("warnings", Json::strs(d.warnings.iter().map(String::as_str)))
        })
        .collect();
    let mut pfx_obj: Json = Json::obj();
    for (k, v) in &r.cloth.by_prefix {
        pfx_obj.put(k, (*v as i64).into());
    }
    Json::obj()
        .with("ok", r.errors.is_empty().into())
        .with("base_model", r.base_model.as_str().into())
        .with("donor_model", r.donor_model.as_str().into())
        .with("base_bone_count", (r.base_bone_count as i64).into())
        .with("donor_bone_count", (r.donor_bone_count as i64).into())
        .with("shared_bone_count", (r.shared_bone_count as i64).into())
        .with("missing_in_donor", Json::strs(r.missing_in_donor.iter().map(String::as_str)))
        .with("diffs", Json::Arr(diffs))
        .with(
            "cloth",
            Json::obj()
                .with("count", (r.cloth.count as i64).into())
                .with("by_prefix", pfx_obj)
                .with("sample", Json::strs(r.cloth.bones.iter().take(12).map(String::as_str))),
        )
        .with("warnings", Json::strs(r.warnings.iter().map(String::as_str)))
        .with("errors", Json::strs(r.errors.iter().map(String::as_str)))
}

fn list_donors(lib: &mut Library, base_name: &str, limit: usize) -> Res<Json> {
    let (base_path, base_bones): (String, Vec<BonePose>) = load_bones(lib, base_name, None)?;
    let base_set: BS<&str> = base_bones.iter().map(|b| b.name.as_str()).collect();
    let files: Vec<String> = lib.fs.list("Model")?;
    let mut rows: Vec<(bool, usize, usize, usize, String)> = Vec::new();
    for rel in files {
        let fname: &str = rel.rsplit('/').next().unwrap_or(&rel);
        if !fname.starts_with("Npc_") || !fname.ends_with(".bfres.zs") || fname.ends_with(".anim.bfres.zs") {
            continue;
        }
        let Ok(Some(raw)) = read_dec(lib, &rel, None) else {
            continue;
        };
        let Ok(bs) = bfres::bones(&raw) else {
            continue;
        };
        if bs.is_empty() {
            continue;
        }
        let shared: usize = bs.iter().filter(|b| base_set.contains(b.name.as_str())).count();
        let cloth_n: usize = cloth_bones(&bs).count;
        rows.push((cloth_n == 0, cloth_n, shared, bs.len(), rel));
    }
    rows.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)).then_with(|| b.2.cmp(&a.2)).then_with(|| a.4.cmp(&b.4)));
    let items: Vec<Json> = rows
        .into_iter()
        .take(limit)
        .map(|(_, cloth_n, shared, total, rel)| {
            Json::obj()
                .with("model", rel.as_str().into())
                .with("shared_bones", (shared as i64).into())
                .with("donor_bones", (total as i64).into())
                .with("cloth_bones", (cloth_n as i64).into())
        })
        .collect();
    Ok(Json::obj()
        .with("ok", true.into())
        .with("base_model", base_path.as_str().into())
        .with("base_bone_count", (base_bones.len() as i64).into())
        .with("donors", Json::Arr(items)))
}

pub fn cli(s: &mut Shelf, o: &Opts) -> Ask<Said> {
    let base: String = o
        .base
        .as_ref()
        .map(|p| p.to_string_lossy().into_owned())
        .or_else(|| o.words.first().cloned())
        .ok_or_else(|| No::from("check-retarget needs --base <BaseActor>".to_string()))?;
    if o.list_donors {
        let limit: usize = o.limit.unwrap_or(25);
        let j: Json = list_donors(&mut s.lib, &base, limit)?;
        return said_code(j, 0);
    }
    let donor: String = o
        .donor
        .clone()
        .or_else(|| o.words.get(1).cloned())
        .ok_or_else(|| No::from("check-retarget needs --donor <DonorModelOrActor> (or --list-donors)".to_string()))?;
    let maps: Vec<(String, String)> = parse_bone_maps(&o.bone_maps)?;
    let (base_path, base_bones): (String, Vec<BonePose>) = load_bones(&mut s.lib, &base, None)?;
    let (donor_path, donor_bones): (String, Vec<BonePose>) = load_bones(&mut s.lib, &donor, None)?;
    let rep: RetargetReport = compare_skeletons(&base_path, &base_bones, &donor_path, &donor_bones, &maps);
    let ok: bool = rep.errors.is_empty();
    said_code(report_json(&rep), if ok { 0 } else { 1 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ootrr_core::bfres::{ROT_EULER, ROT_QUAT};

    fn bone(name: &str, parent: i16, rot_mode: u32, rot: [f32; 4], trans: [f32; 3]) -> BonePose {
        BonePose { name: name.to_string(), parent, scale: [1.0; 3], rot, trans, rot_mode }
    }

    #[test]
    fn feat_compare_skeletons_flags_rotation_position_remap_and_cloth_bones() {
        let half_pi: f32 = std::f32::consts::FRAC_PI_2;
        let base_bs: Vec<BonePose> = vec![
            bone("Root", -1, ROT_EULER, [0.0, 0.0, 0.0, 1.0], [0.0; 3]),
            bone("PlayerRide", 0, ROT_EULER, [0.0, 0.0, 0.0, 1.0], [0.0; 3]),
            bone("Spine_1", 0, ROT_EULER, [half_pi, 0.0, half_pi, 1.0], [0.0, 1.0, 0.0]),
        ];
        let donor_bs: Vec<BonePose> = vec![
            bone("Root", -1, ROT_EULER, [0.0, 0.0, 0.0, 1.0], [0.0; 3]),
            bone("Spine_1", 0, ROT_EULER, [half_pi, 0.0, half_pi, 1.0], [0.0, 1.0, 0.0]),
            bone("Spine_2", 1, ROT_EULER, [0.0, 0.0, 0.0, 1.0], [0.3, 0.0, 0.0]),
            bone("Ph_Skirt_01", 1, ROT_EULER, [0.0, 0.0, 0.0, 1.0], [0.0; 3]),
            bone("Ph_Ribbon_L", 1, ROT_EULER, [0.0, 0.0, 0.0, 1.0], [0.0; 3]),
        ];
        let maps: Vec<(String, String)> = parse_bone_maps(&["PlayerRide=Spine_2".to_string()]).unwrap();
        let rep: RetargetReport = compare_skeletons("Base", &base_bs, "Donor", &donor_bs, &maps);
        assert!(rep.errors.is_empty());
        assert_eq!(rep.cloth.count, 2);
        assert_eq!(rep.diffs.len(), 1);
        assert!(rep.diffs[0].angle_deg > 90.0);
        assert!(rep.diffs[0].pos_delta_m > 1.0);
        assert!(rep.diffs[0].remapped);
        assert!(rep.warnings.iter().any(|w| w.contains("rotation delta")));
        assert!(rep.warnings.iter().any(|w| w.contains("position delta")));
        assert!(rep.warnings.iter().any(|w| w.contains("will not receive")));
        assert!(rep.warnings.iter().any(|w| w.contains("cloth/skirt")));
    }

    #[test]
    fn feat_compare_skeletons_detects_180_deg_quat_rotation_and_rejects_bad_bone_map() {
        let base_bs: Vec<BonePose> = vec![bone("PlayerRide", -1, ROT_QUAT, [0.0, 1.0, 0.0, 0.0], [0.0; 3])];
        let donor_bs: Vec<BonePose> = vec![bone("Root", -1, ROT_QUAT, [0.0, 0.0, 0.0, 1.0], [0.0; 3])];
        let rep: RetargetReport = compare_skeletons(
            "Base",
            &base_bs,
            "Donor",
            &donor_bs,
            &[("PlayerRide".to_string(), "Root".to_string())],
        );
        assert!((rep.diffs[0].angle_deg - 180.0).abs() < 0.1);
        assert_eq!(rep.cloth.count, 0);
        assert!(parse_bone_maps(&["NoEquals".to_string()]).is_err());
        assert!(parse_bone_maps(&["=Root".to_string()]).is_err());
    }
}
