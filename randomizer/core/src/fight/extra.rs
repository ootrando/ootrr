use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::fs;
use std::path::{Path as P, PathBuf as PB};

use crate::error::{Error as E, Res};
use crate::fight::cards::{Cards, MergeOutcome};
use crate::fight::composite::{CompositeCard, CompositeSet};
use crate::fight::recipe::{self, check, validate_multiplayer, Change, Kind, Layers, Recipe, Refusal, FORMAT_V2};
use crate::json::{self as jn, Json as J};
use crate::settings::digest::sha256_hex;

pub const FIGHT_CARDS_FILE: &str = "fight_cards.json";
pub const MP_SCHEMA_FILE: &str = "multiplayer.schema.json";
pub const CARDS_DIR: &str = "cards";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BehaviorOpts {
    pub extra_dir: Option<PB>,
    pub strict: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkippedEntry {
    pub file: String,
    pub enemy: String,
    pub reason: String,
}

#[derive(Clone, Debug)]
pub struct OverlayFile {
    pub file: String,
    pub recipe: Recipe,
}

#[derive(Clone, Debug)]
pub struct LoadedExtra {
    pub cards: Cards,
    pub composites: CompositeSet,
    pub overlays: Vec<OverlayFile>,
    pub extra_behaviors_sha256: String,
    pub skipped: Vec<SkippedEntry>,
    pub warnings: Vec<String>,
}

pub fn canonical_json(v: &J) -> J {
    match v {
        J::Obj(fields) => {
            let mut sorted: Vec<(String, J)> = fields.iter().map(|(k, val)| (k.clone(), canonical_json(val))).collect();
            sorted.sort_by(|a, b| a.0.cmp(&b.0));
            J::Obj(sorted)
        }
        J::Arr(items) => J::Arr(items.iter().map(canonical_json).collect()),
        other => other.clone(),
    }
}

pub fn canonical_json_str(v: &J) -> String {
    canonical_json(v).pretty()
}

pub fn record_skip(
    strict: bool,
    skipped: &mut Vec<SkippedEntry>,
    warnings: &mut Vec<String>,
    file: &str,
    enemy: &str,
    reason: String,
) -> Res<()> {
    let msg: String = if enemy.is_empty() {
        format!("warning: extra behaviors {file}: {reason}")
    } else {
        format!("warning: extra behaviors {file} ({enemy}): {reason}")
    };
    if strict {
        return Err(E::Msg(format!("strict behaviors: {file}: {reason}")));
    }
    warnings.push(msg);
    skipped.push(SkippedEntry {
        file: file.to_string(),
        enemy: enemy.to_string(),
        reason,
    });
    Ok(())
}

pub fn merge_recipe(base: &Recipe, overlay: &Recipe) -> Result<Recipe, Refusal> {
    if base.enemy != overlay.enemy || base.base != overlay.base {
        return Err(Refusal::new(
            Kind::BadTarget,
            format!("overlay target {} (base {}) does not match {} (base {})", overlay.enemy, overlay.base, base.enemy, base.base),
        ));
    }
    let mut out: Recipe = base.clone();
    out.format = out.format.max(overlay.format).max(FORMAT_V2);
    out.changes.extend(overlay.changes.clone());
    out.enhanced.extend(overlay.enhanced.clone());
    out.multiplayer.extend(overlay.multiplayer.clone());
    if !overlay.inherit_base_layers {
        out.inherit_base_layers = false;
    }
    check(&out)?;
    Ok(out)
}

fn check_node_cards(r: &Recipe, cards: &Cards) -> Result<(), String> {
    for c in &r.changes {
        if let Change::Add { card, .. } = c
            && cards.card(card).is_none()
        {
            return Err(format!("unknown node card {card}"));
        }
    }
    Ok(())
}

pub fn load_dir(dir: &P, strict: bool) -> Res<LoadedExtra> {
    if !dir.is_dir() {
        return Err(E::Msg(format!("--extra-behaviors: {} is not a directory", dir.display())));
    }
    let mut cards: Cards = Cards::load()?;
    let mut composites: CompositeSet = CompositeSet::new();
    let mut overlays: Vec<OverlayFile> = Vec::new();
    let mut skipped: Vec<SkippedEntry> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut canonical_entries: Vec<(String, String)> = Vec::new();

    let fc_path: PB = dir.join(FIGHT_CARDS_FILE);
    if fc_path.is_file() {
        let text: String = fs::read_to_string(&fc_path)?;
        match jn::parse(&text) {
            Err(e) => record_skip(strict, &mut skipped, &mut warnings, FIGHT_CARDS_FILE, "", e.to_string())?,
            Ok(parsed_j) => match cards.merge_json(&text) {
                Err(e) => record_skip(strict, &mut skipped, &mut warnings, FIGHT_CARDS_FILE, "", e.to_string())?,
                Ok(outcome) => {
                    let out_m: MergeOutcome = outcome;
                    for dup in out_m.duplicates {
                        record_skip(strict, &mut skipped, &mut warnings, FIGHT_CARDS_FILE, "", format!("duplicate card id {dup}"))?;
                    }
                    canonical_entries.push((FIGHT_CARDS_FILE.to_string(), canonical_json_str(&parsed_j)));
                }
            },
        }
    }

    let cards_dir: PB = dir.join(CARDS_DIR);
    if cards_dir.is_dir() {
        let mut cpaths: Vec<(String, PB)> = Vec::new();
        for entry in fs::read_dir(&cards_dir)? {
            let p: PB = entry?.path();
            if p.is_file() && p.extension().and_then(|x| x.to_str()) == Some("json") {
                let name: String = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                cpaths.push((name, p));
            }
        }
        cpaths.sort_by(|a, b| a.0.cmp(&b.0));
        for (name, p) in cpaths {
            let rel: String = format!("{CARDS_DIR}/{name}");
            let text: String = fs::read_to_string(&p)?;
            let parsed_j: J = match jn::parse(&text) {
                Ok(v) => v,
                Err(e) => {
                    record_skip(strict, &mut skipped, &mut warnings, &rel, "", e.to_string())?;
                    continue;
                }
            };
            let card: CompositeCard = match CompositeCard::parse(&text) {
                Ok(c) => c,
                Err(e) => {
                    record_skip(strict, &mut skipped, &mut warnings, &rel, "", e.to_string())?;
                    continue;
                }
            };
            if let Err(e) = composites.insert(card) {
                record_skip(strict, &mut skipped, &mut warnings, &rel, "", e.to_string())?;
                continue;
            }
            canonical_entries.push((rel, canonical_json_str(&parsed_j)));
        }
    }

    let mp_path: PB = dir.join(MP_SCHEMA_FILE);
    let mut mp_schema: Option<String> = None;
    if mp_path.is_file() {
        let text: String = fs::read_to_string(&mp_path)?;
        match jn::parse(&text) {
            Err(e) => record_skip(strict, &mut skipped, &mut warnings, MP_SCHEMA_FILE, "", e.to_string())?,
            Ok(parsed_j) => {
                canonical_entries.push((MP_SCHEMA_FILE.to_string(), canonical_json_str(&parsed_j)));
                mp_schema = Some(text);
            }
        }
    }

    let mut rpaths: Vec<(String, PB)> = Vec::new();
    for entry in fs::read_dir(dir)? {
        let p: PB = entry?.path();
        if !p.is_file() || p.extension().and_then(|x| x.to_str()) != Some("json") {
            continue;
        }
        let name: String = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if name == FIGHT_CARDS_FILE || name == MP_SCHEMA_FILE {
            continue;
        }
        rpaths.push((name, p));
    }
    rpaths.sort_by(|a, b| a.0.cmp(&b.0));

    let mut merged_by_enemy: BM<String, Recipe> = BM::new();
    for (name, p) in rpaths {
        let text: String = fs::read_to_string(&p)?;
        let raw_j: J = match jn::parse(&text) {
            Ok(v) => v,
            Err(e) => {
                record_skip(strict, &mut skipped, &mut warnings, &name, "", e.to_string())?;
                continue;
            }
        };
        let hint: String = raw_j.get("enemy").and_then(J::as_str).unwrap_or("").to_string();
        let expanded: String = match composites.expand_recipe_json(&text) {
            Ok(s) => s,
            Err(e) => {
                record_skip(strict, &mut skipped, &mut warnings, &name, &hint, e.to_string())?;
                continue;
            }
        };
        let r: Recipe = match recipe::parse(&expanded) {
            Ok(r) => r,
            Err(e) => {
                record_skip(strict, &mut skipped, &mut warnings, &name, &hint, e.to_string())?;
                continue;
            }
        };
        if let Err(e) = check(&r) {
            record_skip(strict, &mut skipped, &mut warnings, &name, &r.enemy, e.to_string())?;
            continue;
        }
        if let Err(e) = check_node_cards(&r, &cards) {
            record_skip(strict, &mut skipped, &mut warnings, &name, &r.enemy, e)?;
            continue;
        }
        if let Some(ref schema_text) = mp_schema
            && let Err(errs) = validate_multiplayer(&r, schema_text)
        {
            record_skip(strict, &mut skipped, &mut warnings, &name, &r.enemy, errs.join(", "))?;
            continue;
        }
        if let Some(prev) = merged_by_enemy.get(&r.enemy) {
            match merge_recipe(prev, &r) {
                Ok(comb) => {
                    merged_by_enemy.insert(r.enemy.clone(), comb);
                }
                Err(e) => {
                    record_skip(strict, &mut skipped, &mut warnings, &name, &r.enemy, e.to_string())?;
                    continue;
                }
            }
        } else {
            merged_by_enemy.insert(r.enemy.clone(), r.clone());
        }
        canonical_entries.push((name.clone(), canonical_json_str(&raw_j)));
        overlays.push(OverlayFile { file: name, recipe: r });
    }

    canonical_entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut buf: Vec<u8> = Vec::new();
    for (rel, body) in &canonical_entries {
        buf.extend_from_slice(rel.as_bytes());
        buf.push(0);
        buf.extend_from_slice(body.as_bytes());
        buf.push(b'\n');
    }
    let extra_behaviors_sha256: String = sha256_hex(&buf);

    Ok(LoadedExtra {
        cards,
        composites,
        overlays,
        extra_behaviors_sha256,
        skipped,
        warnings,
    })
}

pub struct GroupedOverlays {
    pub in_place: BM<String, (Vec<String>, Recipe)>,
    pub clones: BM<String, (Vec<String>, Recipe)>,
}

fn shipped_clone_recipe(enemy: &str) -> Option<&'static str> {
    match enemy {
        "Enemy_C_Anubis" => Some(include_str!("../../../../data/behaviors/Enemy_C_Anubis.json")),
        "Enemy_C_BeamosLongRange" => Some(include_str!("../../../../data/behaviors/Enemy_C_BeamosLongRange.json")),
        "Enemy_C_BigOcto" => Some(include_str!("../../../../data/behaviors/Enemy_C_BigOcto.json")),
        "Enemy_C_BombchuGibdo" => Some(include_str!("../../../../data/behaviors/Enemy_C_BombchuGibdo.json")),
        "Enemy_C_BongoHand" => Some(include_str!("../../../../data/behaviors/Enemy_C_BongoHand.json")),
        "Enemy_C_BubbleBlue" => Some(include_str!("../../../../data/behaviors/Enemy_C_BubbleBlue.json")),
        "Enemy_C_BubbleGreenBig" => Some(include_str!("../../../../data/behaviors/Enemy_C_BubbleGreenBig.json")),
        "Enemy_C_BubbleWhite" => Some(include_str!("../../../../data/behaviors/Enemy_C_BubbleWhite.json")),
        "Enemy_C_DarkLink" => Some(include_str!("../../../../data/behaviors/Enemy_C_DarkLink.json")),
        "Enemy_C_DeadHandHand" => Some(include_str!("../../../../data/behaviors/Enemy_C_DeadHandHand.json")),
        "Enemy_C_DeadHandMob" => Some(include_str!("../../../../data/behaviors/Enemy_C_DeadHandMob.json")),
        "Enemy_C_DeadHandMobHand" => Some(include_str!("../../../../data/behaviors/Enemy_C_DeadHandMobHand.json")),
        "Enemy_C_DeadHandSolo" => Some(include_str!("../../../../data/behaviors/Enemy_C_DeadHandSolo.json")),
        "Enemy_C_Dinolfos" => Some(include_str!("../../../../data/behaviors/Enemy_C_Dinolfos.json")),
        "Enemy_C_Dodongo" => Some(include_str!("../../../../data/behaviors/Enemy_C_Dodongo.json")),
        "Enemy_C_FlareDancer" => Some(include_str!("../../../../data/behaviors/Enemy_C_FlareDancer.json")),
        "Enemy_C_FloormasterMini" => Some(include_str!("../../../../data/behaviors/Enemy_C_FloormasterMini.json")),
        "Enemy_C_Gerudo" => Some(include_str!("../../../../data/behaviors/Enemy_C_Gerudo.json")),
        "Enemy_C_GohmaLaser" => Some(include_str!("../../../../data/behaviors/Enemy_C_GohmaLaser.json")),
        "Enemy_C_GuayBoss" => Some(include_str!("../../../../data/behaviors/Enemy_C_GuayBoss.json")),
        "Enemy_C_GuayFlock" => Some(include_str!("../../../../data/behaviors/Enemy_C_GuayFlock.json")),
        "Enemy_C_KamikazeKeese" => Some(include_str!("../../../../data/behaviors/Enemy_C_KamikazeKeese.json")),
        "Enemy_C_KnuckleBlack" => Some(include_str!("../../../../data/behaviors/Enemy_C_KnuckleBlack.json")),
        "Enemy_C_KnuckleSilver" => Some(include_str!("../../../../data/behaviors/Enemy_C_KnuckleSilver.json")),
        "Enemy_C_KnuckleWhite" => Some(include_str!("../../../../data/behaviors/Enemy_C_KnuckleWhite.json")),
        "Enemy_C_Leever" => Some(include_str!("../../../../data/behaviors/Enemy_C_Leever.json")),
        "Enemy_C_LeeverGiant" => Some(include_str!("../../../../data/behaviors/Enemy_C_LeeverGiant.json")),
        "Enemy_C_LikeLikeStorage" => Some(include_str!("../../../../data/behaviors/Enemy_C_LikeLikeStorage.json")),
        "Enemy_C_MiddleBossLizalfos" => Some(include_str!("../../../../data/behaviors/Enemy_C_MiddleBossLizalfos.json")),
        "Enemy_C_MimicGossipStone" => Some(include_str!("../../../../data/behaviors/Enemy_C_MimicGossipStone.json")),
        "Enemy_C_MoblinClub" => Some(include_str!("../../../../data/behaviors/Enemy_C_MoblinClub.json")),
        "Enemy_C_MoblinSpear" => Some(include_str!("../../../../data/behaviors/Enemy_C_MoblinSpear.json")),
        "Enemy_C_PoeBig" => Some(include_str!("../../../../data/behaviors/Enemy_C_PoeBig.json")),
        "Enemy_C_PoeBlue" => Some(include_str!("../../../../data/behaviors/Enemy_C_PoeBlue.json")),
        "Enemy_C_PoeFire" => Some(include_str!("../../../../data/behaviors/Enemy_C_PoeFire.json")),
        "Enemy_C_PoeFlat" => Some(include_str!("../../../../data/behaviors/Enemy_C_PoeFlat.json")),
        "Enemy_C_PoeGreen" => Some(include_str!("../../../../data/behaviors/Enemy_C_PoeGreen.json")),
        "Enemy_C_PoeMeg" => Some(include_str!("../../../../data/behaviors/Enemy_C_PoeMeg.json")),
        "Enemy_C_PoeRed" => Some(include_str!("../../../../data/behaviors/Enemy_C_PoeRed.json")),
        "Enemy_C_PoeSharp" => Some(include_str!("../../../../data/behaviors/Enemy_C_PoeSharp.json")),
        "Enemy_C_ShellBlade" => Some(include_str!("../../../../data/behaviors/Enemy_C_ShellBlade.json")),
        "Enemy_C_Skullfloortulla" => Some(include_str!("../../../../data/behaviors/Enemy_C_Skullfloortulla.json")),
        "Enemy_C_SkullKid" => Some(include_str!("../../../../data/behaviors/Enemy_C_SkullKid.json")),
        "Enemy_C_Stalchild" => Some(include_str!("../../../../data/behaviors/Enemy_C_Stalchild.json")),
        "Enemy_C_StalchildBig" => Some(include_str!("../../../../data/behaviors/Enemy_C_StalchildBig.json")),
        "Enemy_C_Tailpasaran" => Some(include_str!("../../../../data/behaviors/Enemy_C_Tailpasaran.json")),
        "Enemy_C_TektiteBlue" => Some(include_str!("../../../../data/behaviors/Enemy_C_TektiteBlue.json")),
        "Enemy_C_TektiteRed" => Some(include_str!("../../../../data/behaviors/Enemy_C_TektiteRed.json")),
        "Enemy_C_TitanTektite" => Some(include_str!("../../../../data/behaviors/Enemy_C_TitanTektite.json")),
        "Enemy_C_TorchSlug" => Some(include_str!("../../../../data/behaviors/Enemy_C_TorchSlug.json")),
        "Enemy_C_Volvagia" => Some(include_str!("../../../../data/behaviors/Enemy_C_Volvagia.json")),
        "Enemy_C_Wallmaster" => Some(include_str!("../../../../data/behaviors/Enemy_C_Wallmaster.json")),
        _ => None,
    }
}

impl LoadedExtra {
    pub fn group_overlays(&self) -> GroupedOverlays {
        let mut in_place: BM<String, (Vec<String>, Recipe)> = BM::new();
        let mut clones: BM<String, (Vec<String>, Recipe)> = BM::new();
        for ov in &self.overlays {
            let target: &mut BM<String, (Vec<String>, Recipe)> = if ov.recipe.enemy == ov.recipe.base {
                &mut in_place
            } else {
                &mut clones
            };
            if let Some((files, existing)) = target.get_mut(&ov.recipe.enemy) {
                if let Ok(comb) = merge_recipe(existing, &ov.recipe) {
                    *existing = comb;
                    files.push(ov.file.clone());
                }
            } else {
                target.insert(ov.recipe.enemy.clone(), (vec![ov.file.clone()], ov.recipe.clone()));
            }
        }
        GroupedOverlays { in_place, clones }
    }

    pub fn build_layers(
        &self,
        enhanced: bool,
        strict: bool,
        skipped: &mut Vec<SkippedEntry>,
        warnings: &mut Vec<String>,
    ) -> Res<(Layers, BS<String>)> {
        let g: GroupedOverlays = self.group_overlays();
        let mut bases: BM<String, Recipe> = Layers::enhanced(enhanced).bases;
        let mut overlay_files: BM<String, String> = BM::new();
        let mut refused_enemies: BS<String> = BS::new();
        for (k, (files, r)) in g.in_place {
            let label: String = files.join(", ");
            let cand: Result<Recipe, Refusal> = match bases.get(&k) {
                Some(prev) => merge_recipe(prev, &r),
                None => Ok(r),
            };
            match cand.and_then(|c| c.resolve_layers(None, enhanced, true, &[]).map(|_| c)) {
                Ok(comb) => {
                    overlay_files.insert(k.clone(), label);
                    bases.insert(k, comb);
                }
                Err(e) => {
                    refused_enemies.insert(k.clone());
                    record_skip(strict, skipped, warnings, &label, &k, e.to_string())?;
                }
            }
        }
        let mut overlays: BM<String, Recipe> = BM::new();
        for (k, (files, r)) in g.clones {
            let label: String = files.join(", ");
            let base: Option<&Recipe> = bases.get(&r.base);
            if crate::custom_enemies::has_consumer(&k) {
                if let Some(raw) = shipped_clone_recipe(&k) {
                    let check_res: Result<Recipe, Refusal> = recipe::parse(raw)
                        .and_then(|shipped| merge_recipe(&shipped, &r))
                        .and_then(|merged| merged.resolve_layers(base, enhanced, true, &[]));
                    if let Err(e) = check_res {
                        refused_enemies.insert(k.clone());
                        record_skip(strict, skipped, warnings, &label, &k, e.to_string())?;
                        continue;
                    }
                }
                overlay_files.insert(k.clone(), label);
                overlays.insert(k, r);
                continue;
            }
            match r.resolve_layers(base, enhanced, true, &[]) {
                Ok(_) => {
                    overlay_files.insert(k.clone(), label);
                    overlays.insert(k, r);
                }
                Err(e) => {
                    refused_enemies.insert(k.clone());
                    record_skip(strict, skipped, warnings, &label, &k, e.to_string())?;
                }
            }
        }
        Ok((
            Layers {
                enhanced,
                multiplayer: true,
                bases,
                overlays,
                overlay_files,
                cards: Some(self.cards.clone()),
            },
            refused_enemies,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PB {
        let p: PB = std::env::temp_dir().join(format!("ootrr-t07-extra-{name}"));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn feat_extra_behaviors_sha256_is_identical_across_crlf_and_lf() {
        let lf_dir: PB = temp_dir("lf");
        let crlf_dir: PB = temp_dir("crlf");
        let recipe_lf: &str = "{\n  \"format\": 2,\n  \"enemy\": \"Enemy_IronKnuckle_White\",\n  \"base\": \"Enemy_IronKnuckle_White\",\n  \"changes\": [\n    {\"op\": \"behavior\", \"id\": \"g1\", \"card\": \"gamedata_int_gte\", \"values\": {\"value\": 2}}\n  ]\n}\n";
        let recipe_crlf: String = recipe_lf.replace('\n', "\r\n");
        let card_lf: &str = "{\n  \"format\": 1,\n  \"card\": \"mp_gate\",\n  \"params\": {\"min\": 2},\n  \"expand\": [\n    {\"op\": \"behavior\", \"id\": \"${id}_g\", \"card\": \"gamedata_int_gte\", \"values\": {\"value\": \"${min}\"}}\n  ]\n}\n";
        let card_crlf: String = card_lf.replace('\n', "\r\n");
        fs::create_dir_all(lf_dir.join("cards")).unwrap();
        fs::create_dir_all(crlf_dir.join("cards")).unwrap();
        fs::write(lf_dir.join("001-knuckle.json"), recipe_lf).unwrap();
        fs::write(crlf_dir.join("001-knuckle.json"), &recipe_crlf).unwrap();
        fs::write(lf_dir.join("cards").join("mp_gate.json"), card_lf).unwrap();
        fs::write(crlf_dir.join("cards").join("mp_gate.json"), &card_crlf).unwrap();

        let a: LoadedExtra = load_dir(&lf_dir, true).unwrap();
        let b: LoadedExtra = load_dir(&crlf_dir, true).unwrap();
        assert_eq!(a.extra_behaviors_sha256, b.extra_behaviors_sha256);
        assert!(a.skipped.is_empty());
        assert_eq!(a.overlays.len(), 1);

        let _ = fs::remove_dir_all(&lf_dir);
        let _ = fs::remove_dir_all(&crlf_dir);
    }

    #[test]
    fn feat_valid_and_broken_overlay_skips_in_default_mode_and_fails_in_strict_mode() {
        let dir: PB = temp_dir("mixed");
        let valid: &str = r#"{"format": 2, "enemy": "Enemy_IronKnuckle_White", "base": "Enemy_IronKnuckle_White", "changes": [{"op": "behavior", "id": "g1", "card": "gamedata_int_gte", "values": {"value": 2}}]}"#;
        let broken: &str = r#"{"format": 2, "enemy": "Enemy_Moblin_Club", "base": "Enemy_Moblin_Club", "unknown_key": 1, "changes": []}"#;
        fs::write(dir.join("001-valid.json"), valid).unwrap();
        fs::write(dir.join("002-broken.json"), broken).unwrap();

        let relaxed: LoadedExtra = load_dir(&dir, false).unwrap();
        assert_eq!(relaxed.overlays.len(), 1);
        assert_eq!(relaxed.overlays[0].recipe.enemy, "Enemy_IronKnuckle_White");
        assert_eq!(relaxed.skipped.len(), 1);
        assert_eq!(relaxed.skipped[0].file, "002-broken.json");
        assert_eq!(relaxed.skipped[0].enemy, "Enemy_Moblin_Club");
        assert!(!relaxed.warnings.is_empty());

        let strict: Res<LoadedExtra> = load_dir(&dir, true);
        assert!(strict.is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn feat_shipped_clone_overlay_overrides_shipped_card_in_default_and_strict_modes() {
        let dir: PB = temp_dir("shipped-clone-override");
        let ov: &str = concat!(
            r#"{"format": 2, "enemy": "Enemy_C_KnuckleWhite", "base": "Enemy_IronKnuckle_White", "changes": [], "multiplayer": ["#,
            r#"{"op": "override", "id": "can_hurt_other_enemies", "card": "can_hurt_other_enemies", "values": {"protect_self": false}}"#,
            r#"]}"#
        );
        fs::write(dir.join("001-knuckle-clone.json"), ov).unwrap();

        for strict in [false, true] {
            let loaded: LoadedExtra = load_dir(&dir, strict).unwrap();
            let mut skipped: Vec<SkippedEntry> = loaded.skipped.clone();
            let mut warnings: Vec<String> = loaded.warnings.clone();
            let (layers, refused): (Layers, BS<String>) = loaded.build_layers(false, strict, &mut skipped, &mut warnings).unwrap();
            assert!(skipped.is_empty());
            assert!(refused.is_empty());
            assert!(layers.overlays.contains_key("Enemy_C_KnuckleWhite"));
            assert_eq!(layers.overlay_files.get("Enemy_C_KnuckleWhite").map(String::as_str), Some("001-knuckle-clone.json"));
            let shipped: Recipe = recipe::parse(include_str!("../../../../data/behaviors/Enemy_C_KnuckleWhite.json")).unwrap();
            let resolved: Recipe = layers.resolve(&shipped).unwrap();
            let has_override: bool = resolved.changes.iter().any(|c| match c {
                Change::Behavior { id, values, .. } => {
                    id == "can_hurt_other_enemies" && values.iter().any(|(k, v)| k == "protect_self" && *v == J::Bool(false))
                }
                _ => false,
            });
            assert!(has_override);
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn feat_strict_behaviors_catches_invalid_shipped_clone_overlay_even_when_unplaced() {
        let dir: PB = temp_dir("shipped-clone-invalid-strict");
        let ov: &str = concat!(
            r#"{"format": 2, "enemy": "Enemy_C_KnuckleWhite", "base": "Enemy_IronKnuckle_White", "changes": [], "multiplayer": ["#,
            r#"{"op": "disable", "id": "does_not_exist_in_shipped_recipe"}"#,
            r#"]}"#
        );
        fs::write(dir.join("001-bad-knuckle-clone.json"), ov).unwrap();

        let relaxed_loaded: LoadedExtra = load_dir(&dir, false).unwrap();
        let mut skipped: Vec<SkippedEntry> = relaxed_loaded.skipped.clone();
        let mut warnings: Vec<String> = relaxed_loaded.warnings.clone();
        let (layers, refused): (Layers, BS<String>) = relaxed_loaded.build_layers(false, false, &mut skipped, &mut warnings).unwrap();
        assert!(refused.contains("Enemy_C_KnuckleWhite"));
        assert!(!layers.overlays.contains_key("Enemy_C_KnuckleWhite"));
        assert_eq!(skipped.len(), 1);
        assert_eq!(skipped[0].enemy, "Enemy_C_KnuckleWhite");
        assert!(!warnings.is_empty());

        let strict_loaded: LoadedExtra = load_dir(&dir, true).unwrap();
        let mut strict_skipped: Vec<SkippedEntry> = strict_loaded.skipped.clone();
        let mut strict_warnings: Vec<String> = strict_loaded.warnings.clone();
        let res: Res<(Layers, BS<String>)> = strict_loaded.build_layers(false, true, &mut strict_skipped, &mut strict_warnings);
        assert!(res.is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn feat_every_shipped_clone_recipe_is_registered_in_extra() {
        let dir: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../data/behaviors");
        let mut checked: usize = 0;
        for entry in fs::read_dir(&dir).unwrap() {
            let p: PB = entry.unwrap().path();
            if p.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else { continue };
            if !stem.starts_with("Enemy_C_") {
                continue;
            }
            if crate::custom_enemies::has_consumer(stem) {
                assert!(shipped_clone_recipe(stem).is_some(), "missing shipped_clone_recipe arm for {stem}");
                checked += 1;
            }
        }
        assert!(checked >= 30, "expected >= 30 shipped clone recipes, got {checked}");
    }
}
