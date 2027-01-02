//! The OOTRR icon on the item button, drawn in place of the amiibo icon. The button's three
//! textures (the gold icon, its white silhouette and its glow) are in the Common texture archive;
//! each is patched in place the way the title logo is, from blocks drawn by OOTRR.

use std::fs;
use std::path::{Path as P, PathBuf as PB};
use std::sync::OnceLock;

use crate::error::{Error as E, Res};
use crate::json::{self, Json};
use crate::romfs::Romfs;
use crate::title_logo::{self, Patch, State};

pub const JSON: &str = include_str!("../../../data/hud_icon.json");

pub const SETTING_WHERE: &str = "turn off \"OOTRR icon on the item button\" in the Buttons section of the Cosmetics page (--no-hud-icon on the command line)";

fn parse() -> Res<(Vec<String>, Vec<Patch>)> {
    let j: Json = json::parse(JSON)?;
    let files: Vec<String> = title_logo::files_of(&j)?;
    let ps: Vec<Patch> = j.get("textures").and_then(|v| v.as_arr()).ok_or(E::Format("item button icon: textures are missing"))?.iter().map(|t| title_logo::patch_from(t, files.clone())).collect::<Res<_>>()?;
    if files.len() != 1 || ps.is_empty() {
        return Err(E::Format("item button icon: the patch needs one file and at least one texture"));
    }
    Ok((files, ps))
}

/// The archive the icon is drawn into, and one patch per texture.
pub fn patches() -> Res<&'static (Vec<String>, Vec<Patch>)> {
    static P: OnceLock<Result<(Vec<String>, Vec<Patch>), String>> = OnceLock::new();
    P.get_or_init(|| parse().map_err(|e| e.to_string())).as_ref().map_err(|e| E::Msg(e.clone()))
}

/// Whether `raw` is the Common texture archive with the icon already drawn.
pub fn drawn(raw: &[u8]) -> bool {
    patches().is_ok_and(|(_, ps)| ps.iter().all(|p| matches!(title_logo::state(raw, p), Ok(State::Done))))
}

/// Whether an OOTRR build wrote `raw`: the icon, or the title logo, is drawn in it.
fn ours(raw: &[u8]) -> bool {
    drawn(raw) || title_logo::patch().is_ok_and(|p| title_logo::ours(raw, &p))
}

pub fn conflict_message(found: &[(String, String)], dir: &P) -> String {
    let mods: Vec<String> = found.iter().map(|(m, _)| format!("\"{m}\"")).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    format!(
        "The OOTRR icon on the item button conflicts with another mod in {}: {} also changes the menu textures the icon is drawn into (Common.Product.100.Nin_Ounce_NVN2.bntx.zs). Two mods cannot both change the same file, so one of them would be lost. To build, {SETTING_WHERE}, or move the other mod out of that folder.",
        dir.display(),
        mods.join(" and ")
    )
}

fn check(mod_root: &P, rf: &mut Romfs) -> Res<()> {
    let (files, ps) = patches()?;
    let found: Vec<(String, String)> = title_logo::conflicts_by(mod_root, files, rf, &ours);
    if !found.is_empty() {
        return Err(E::Msg(conflict_message(&found, mod_root.parent().unwrap_or(mod_root))));
    }
    let raw: Vec<u8> = rf.read_zs(&files[0])?;
    for p in ps {
        if let Err(e) = title_logo::state(&raw, p) {
            return Err(E::Msg(format!("The OOTRR icon on the item button cannot be drawn: {} in the game folder is not the game's own ({e}). A mod's files were probably copied into the game folder. Use a clean copy of the game, or {SETTING_WHERE}.", files[0])));
        }
    }
    Ok(())
}

pub fn preflight(mod_root: &P, romfs: &P) -> Res<()> {
    check(mod_root, &mut Romfs::open(romfs)?)
}

/// Draws the icon into the mod's copy of the Common texture archive (the one the title logo wrote,
/// when it wrote one; the game's otherwise). The game's compressed blocks before the icon are kept.
pub fn apply(mod_root: &P, romfs: &P) -> Res<Vec<String>> {
    let mut rf: Romfs = Romfs::open(romfs)?;
    check(mod_root, &mut rf)?;
    let (files, ps) = patches()?;
    let f: &String = &files[0];
    let out: PB = mod_root.join("romfs").join(f);
    let mut raw: Vec<u8> = if out.is_file() { rf.zs.decompress(&fs::read(&out)?)? } else { rf.read_zs(f)? };
    let mut changed: bool = false;
    for p in ps {
        changed |= title_logo::apply_raw(&mut raw, p)?;
    }
    if !changed {
        return Ok(Vec::new());
    }
    let z: Vec<u8> = title_logo::repack(&rf.read(f)?, &raw)?;
    if let Some(d) = out.parent() {
        fs::create_dir_all(d)?;
    }
    let mb: f64 = z.len() as f64 / 1_048_576.0;
    fs::write(&out, z)?;
    Ok(vec![format!("Item button: the OOTRR icon is drawn in place of the amiibo icon in {f} ({mb:.1} MB)")])
}
