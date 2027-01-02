mod build;
pub mod file;

pub(crate) use build::write;
pub use build::{check, code, paint, renamed};
use file::Recolour;

use std::collections::BTreeMap as BM;
use std::collections::BTreeSet as BS;

use ootrr_game::bfres::{self, Mat};
use ootrr_game::tex::bntx::{self, Tex};
use ootrr_game::tex::surface;
use crate::byml::{Byml, Node};
use crate::custom_enemies::{likelike_storage, pack as pk};
use crate::error::{Error as E, Res};
use crate::key_colors::look::SHINE;
use crate::pickup_pack::closure::{chain, norm, Chain, Pool, PARENT};
use crate::sarc;
use crate::song_models::NAMES;

pub type Read<'a> = &'a mut dyn FnMut(&str) -> Res<Option<Vec<u8>>>;

pub const PLAIN: [&str; 20] = [
    "Enemy_C_Anubis",
    "Enemy_C_BigOcto",
    "Enemy_C_BubbleGreenBig",
    "Enemy_C_Dodongo",
    "Enemy_C_FlareDancer",
    "Enemy_C_Leever",
    "Enemy_C_LeeverGiant",
    "Enemy_C_MoblinClub",
    "Enemy_C_MoblinSpear",
    "Enemy_C_PoeBig",
    "Enemy_C_PoeBlue",
    "Enemy_C_PoeFlat",
    "Enemy_C_PoeGreen",
    "Enemy_C_PoeMeg",
    "Enemy_C_PoeRed",
    "Enemy_C_PoeSharp",
    "Enemy_C_Skullfloortulla",
    "Enemy_C_Stalchild",
    "Enemy_C_StalchildBig",
    "Enemy_C_Tailpasaran",
];
pub const LOOK: [&str; 14] = [
    "Enemy_C_BubbleBlue",
    "Enemy_C_BubbleWhite",
    "Enemy_C_FloormasterMini",
    "Enemy_C_GuayBoss",
    "Enemy_C_GuayFlock",
    "Enemy_C_KnuckleBlack",
    "Enemy_C_KnuckleSilver",
    "Enemy_C_KnuckleWhite",
    "Enemy_C_MiddleBossLizalfos",
    "Enemy_C_PoeFire",
    "Enemy_C_SkullKid",
    "Enemy_C_TektiteBlue",
    "Enemy_C_TektiteRed",
    "Enemy_C_Wallmaster",
];
pub const NOT: [(&str, &str); 14] = [
    ("Enemy_C_BeamosLongRange", "part of its grey is set in its materials, so the picture on the page would be wrong"),
    ("Enemy_C_BombchuGibdo", "it wears a retargeted NPC model"),
    ("Enemy_C_BongoHand", "a custom build step makes its stealth and effects"),
    ("Enemy_C_DarkLink", "it wears the skins of Link"),
    ("Enemy_C_DeadHandHand", "it shares its skin with the Dead Hand body"),
    ("Enemy_C_DeadHandMob", "a custom build step sets up its body and hands"),
    ("Enemy_C_DeadHandMobHand", "it shares its skin with the Dead Hand Mob body"),
    ("Enemy_C_DeadHandSolo", "a custom build step sets up its solo encounter"),
    ("Enemy_C_Gerudo", "it wears the skins of the Gerudo"),
    ("Enemy_C_KamikazeKeese", "a custom build step adds its bomb and effects"),
    ("Enemy_C_LikeLikeStorage", "a build step of its own paints its model"),
    ("Enemy_C_MimicGossipStone", "it wears the model of a Gossip Stone"),
    ("Enemy_C_TitanTektite", "a custom build step drives its glow and scale"),
    ("Enemy_C_Volvagia", "a build step of its own makes it"),
];
pub const ENDS: [&str; 2] = ["_Alb", "_Emc"];
const GLOW_END: &str = "_Emc";
const SHARED: &str = "CmnTex";
const WORD: &str = "Enemy";
const SWITCH: &str = "ns_enable_emission";
const MAX_NAME: usize = 96;
const MODEL_INFO: &str = "ModelInfoRef";
const ANIM_REF: &str = "AnimationRef";
const ANIM_RES: &str = "AnimationResources";
const FMDB: &str = "FmdbName";
const PROJECT: &str = "ModelProjectName";
const DEPTH: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skin {
    pub name: String,
    pub glow: bool,
    pub why: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Light {
    pub name: String,
    pub value: f32,
    pub on: bool,
    pub animated: bool,
}

impl Light {
    pub fn why(&self) -> Option<String> {
        if !self.on {
            Some(format!("the glow of {} is switched off in the model, so a strength shows nothing", self.name))
        } else if self.animated {
            Some(format!("an animation sets the glow of {}, so the strength in the model is not kept", self.name))
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    pub class: String,
    pub why: Option<String>,
    pub skins: Vec<Skin>,
    pub glow: Vec<Light>,
}

struct Look {
    pub mi: String,
    pub project: String,
    pub fmdb: String,
    pub model: Vec<u8>,
    pub own: Option<Vec<u8>>,
    pub in_model: Vec<String>,
    pub in_own: Vec<String>,
    pub skins: Vec<Skin>,
    pub glow: Vec<Light>,
    pub key: u64,
}

fn allowed(class: &str) -> Result<(), String> {
    if PLAIN.contains(&class) || LOOK.contains(&class) {
        return Ok(());
    }
    match NOT.iter().find(|n| n.0 == class) {
        Some((_, why)) => Err(format!("{class} cannot take a recolour: {why}.")),
        None => Err(format!("{class} is not a custom enemy that can take a recolour.")),
    }
}

pub fn base(class: &str) -> Option<&'static str> {
    super::base_of(class).or_else(|| (class == likelike_storage::CLASS).then_some(likelike_storage::BASE))
}

pub fn stem(s: &str) -> &str {
    s.split('.').next().unwrap_or(s)
}

pub fn is_skin(s: &str) -> bool {
    let (st, n): (&str, Option<&str>) = match s.split_once('.') {
        Some((a, b)) => (a, Some(b)),
        None => (s, None),
    };
    let ok: bool = !st.is_empty() && st.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    s.len() <= MAX_NAME && ok && ENDS.iter().any(|e| st.ends_with(e)) && n.is_none_or(|n| (1..=2).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()))
}

pub fn is_glow(s: &str) -> bool {
    is_skin(s) && stem(s).ends_with(GLOW_END)
}

pub fn tex_path(name: &str) -> String {
    format!("Tex/{name}.bntx.zs")
}

fn model_path(project: &str, fmdb: &str) -> String {
    format!("Model/{project}.{fmdb}.bfres.zs")
}

pub fn anim_path(project: &str) -> String {
    format!("Model/{project}.anim.bfres.zs")
}

fn named(b: &[u8]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for i in 0..b.len().saturating_sub(2) {
        let n: usize = u16::from_le_bytes([b[i], b[i + 1]]) as usize;
        if n == 0 || n > MAX_NAME || b.get(i + 2 + n) != Some(&0) {
            continue;
        }
        let Some(t) = b.get(i + 2..i + 2 + n).and_then(|s| std::str::from_utf8(s).ok()) else { continue };
        if is_skin(t) && stem(t).len() > ENDS[0].len() && !out.iter().any(|o| o == t) {
            out.push(t.to_string());
        }
    }
    out
}

fn node_in(p: &Pool, path: &str, key: &str) -> Res<Option<Node>> {
    let mut at: String = path.to_string();
    for _ in 0..DEPTH {
        if p.get(&at).is_none() {
            return Ok(None);
        }
        let y: Byml = p.byml(&at)?;
        if let Some(v) = y.root.get(key) {
            return Ok(Some(v.clone()));
        }
        match y.root.get(PARENT).and_then(|v| v.as_str()).and_then(norm) {
            Some(up) => at = up,
            None => return Ok(None),
        }
    }
    Err(E::Msg(format!("custom enemy skins: {path} has a parent chain that does not end")))
}

fn text_in(p: &Pool, path: &str, key: &str) -> Res<String> {
    match node_in(p, path, key)? {
        Some(Node::Str(s)) if !s.is_empty() => Ok(s),
        _ => Err(E::Msg(format!("custom enemy skins: {path} names no {key}"))),
    }
}

pub fn anim_files(p: &Pool, actor: &str) -> Res<Vec<String>> {
    let c: Chain = chain(p, actor)?;
    let mut out: Vec<String> = Vec::new();
    let mut add = |s: &str| {
        if !s.is_empty() && !out.iter().any(|o| o == s) {
            out.push(s.to_string());
        }
    };
    if let Some(ar) = c.comps.get(ANIM_REF).and_then(|r| norm(r))
        && let Some(Node::Arr(a)) = node_in(p, &ar, ANIM_RES)?
    {
        for s in a.iter().filter_map(|i| i.get(PROJECT).and_then(|v| v.as_str())) {
            add(s);
        }
    }
    if let Some(mi) = c.comps.get(MODEL_INFO).and_then(|r| norm(r)) {
        for k in [PROJECT, FMDB] {
            if let Some(Node::Str(s)) = node_in(p, &mi, k)? {
                add(&s);
            }
        }
    }
    Ok(out.iter().map(|s| anim_path(s)).collect())
}

pub fn glows(model: &[u8], names: &[u8], anims: &[&[u8]]) -> Res<(u64, Vec<Light>)> {
    let ks: BM<String, u64> = bfres::keys(names)?;
    let (Some(key), Some(on)) = (ks.get(SHINE).copied(), ks.get(SWITCH).copied()) else {
        return Err(E::Msg(format!("custom enemy skins: {NAMES} names no {SHINE} or no {SWITCH}")));
    };
    let ms: Vec<Mat> = bfres::mats(model)?;
    let mut out: Vec<Light> = Vec::new();
    for m in &ms {
        let Some(p) = bfres::scalar(std::slice::from_ref(m), &m.name, key) else { continue };
        if out.iter().any(|l| l.name == m.name) {
            continue;
        }
        let lit: bool = bfres::options(model, m)?.get(&on).and_then(Option::as_deref) == Some("1");
        out.push(Light { name: m.name.clone(), value: bfres::read1(model, p.at)?, on: lit, animated: false });
    }
    let mut set: Option<BS<String>> = Some(BS::new());
    for a in anims.iter().filter(|a| a.windows(8).any(|w| w == key.to_le_bytes())) {
        match (bfres::animated(a, key)?, set.as_mut()) {
            (Some(s), Some(all)) => all.extend(s),
            _ => set = None,
        }
    }
    for l in &mut out {
        l.animated = set.as_ref().is_none_or(|s| s.contains(&l.name));
    }
    Ok((key, out))
}

fn need(read: Read, p: &str) -> Res<Vec<u8>> {
    read(p)?.ok_or_else(|| E::Msg(format!("custom enemy skins: the game has no {p}")))
}

fn skin_why(read: Read, n: &str, shared: &BM<String, String>, only: Option<&[String]>) -> Res<Option<String>> {
    if n.contains(SHARED) {
        return Ok(Some(format!("{n} is shared with other characters")));
    }
    if let Some(a) = shared.get(stem(n)) {
        return Ok(Some(format!("{n} is picked by the animation {a}, which the build does not copy")));
    }
    if !n.contains(WORD) {
        return Ok(Some(format!("{n} has no {WORD} in its name, so no copy can be named after it")));
    }
    if only.is_some_and(|o| !o.iter().any(|x| x == n)) {
        return Ok(None);
    }
    let Some(raw) = read(&tex_path(n))? else {
        return Ok(Some(format!("the game has no texture {n}")));
    };
    let ts: Vec<Tex> = bntx::parse(&raw)?;
    Ok(match bntx::find(&ts, n) {
        None => Some(format!("the file of {n} holds no texture of that name")),
        Some(t) if surface::grey(t.fmt) => Some(format!("{n} is a grey mask with no colour to change")),
        Some(t) if surface::kind(t.fmt).is_none() => Some(format!("{n} has a format the build cannot paint")),
        Some(_) => None,
    })
}

fn look(read: Read, p: &Pool, actor: &str, only: Option<&[String]>) -> Res<Look> {
    let c: Chain = chain(p, actor)?;
    let mi: String = c.comps.get(MODEL_INFO).and_then(|r| norm(r)).ok_or_else(|| E::Msg(format!("custom enemy skins: {actor} has no {MODEL_INFO}")))?;
    let project: String = text_in(p, &mi, PROJECT)?;
    let fmdb: String = text_in(p, &mi, FMDB)?;
    let model: Vec<u8> = need(read, &model_path(&project, &fmdb))?;
    let own_path: String = anim_path(&project);
    let mut own: Option<Vec<u8>> = None;
    let mut others: Vec<(String, Vec<u8>)> = Vec::new();
    for a in anim_files(p, actor)? {
        let Some(b) = read(&a)? else { continue };
        if a == own_path {
            own = Some(b);
        } else {
            others.push((a, b));
        }
    }
    let in_model: Vec<String> = named(&model);
    let in_own: Vec<String> = own.as_deref().map(named).unwrap_or_default();
    let mut names: Vec<String> = in_model.clone();
    names.extend(in_own.iter().filter(|n| !in_model.contains(n)).cloned());
    let stems: BS<String> = names.iter().map(|n| stem(n).to_string()).collect();
    let mut shared: BM<String, String> = BM::new();
    for (a, b) in &others {
        for n in named(b).into_iter().filter(|n| stems.contains(stem(n))) {
            shared.entry(stem(&n).to_string()).or_insert_with(|| a.clone());
            if !names.contains(&n) {
                names.push(n);
            }
        }
    }
    let mut skins: Vec<Skin> = Vec::new();
    for n in names {
        let why: Option<String> = skin_why(read, &n, &shared, only)?;
        skins.push(Skin { glow: is_glow(&n), name: n, why });
    }
    let names_file: Vec<u8> = need(read, NAMES)?;
    let mut anims: Vec<&[u8]> = others.iter().map(|o| o.1.as_slice()).collect();
    anims.extend(own.as_deref());
    let (key, glow): (u64, Vec<Light>) = glows(&model, &names_file, &anims)?;
    Ok(Look { mi, project, fmdb, model, own, in_model, in_own, skins, glow, key })
}

pub fn verdict(read: Read, class: &str) -> Res<Verdict> {
    let mut v: Verdict = Verdict { class: class.to_string(), why: None, skins: Vec::new(), glow: Vec::new() };
    if let Err(why) = allowed(class) {
        v.why = Some(why);
        return Ok(v);
    }
    let b: &str = base(class).ok_or_else(|| E::Msg(format!("custom enemy skins: {class} names no base")))?;
    let raw: Vec<u8> = need(read, &pk::pack_of(b))?;
    let mut p: Pool = Pool::default();
    p.add_pack(&sarc::parse(&raw)?)?;
    let l: Look = look(read, &p, b, None)?;
    if !l.fmdb.contains(WORD) || (!l.in_own.is_empty() && !l.project.contains(WORD)) {
        v.why = Some(format!("{class} cannot take a recolour: its model has no {WORD} in its name, so no copy can be named after it."));
        return Ok(v);
    }
    let mut unnamed: Vec<Skin> = Vec::new();
    for s in l.skins.iter().filter(|s| s.name.contains('.')) {
        for n in variants(&s.name) {
            if l.skins.iter().chain(&unnamed).any(|k| k.name == n) || read(&tex_path(&n))?.is_none() {
                continue;
            }
            let why: String = format!("{n} is named in no model or animation file of the enemy, so no copy can be pointed at it");
            unnamed.push(Skin { glow: is_glow(&n), name: n, why: Some(why) });
        }
    }
    v.skins = l.skins;
    v.skins.extend(unnamed);
    v.glow = l.glow;
    Ok(v)
}

pub fn variants(skin: &str) -> Vec<String> {
    let Some((stem, _)) = skin.split_once('.') else {
        return vec![skin.to_string()];
    };
    let mut out: Vec<String> = Vec::new();
    for n in 0..100 {
        for s in [n.to_string(), format!("{n:02}")] {
            let v: String = format!("{stem}.{s}");
            if !out.contains(&v) {
                out.push(v);
            }
        }
    }
    out
}

fn sources_of(class: &str) -> &'static [&'static str] {
    READS.iter().find(|r| r.0 == class).map(|r| r.1).unwrap_or(&[])
}

fn reads(rs: &[Recolour]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for r in rs {
        out.extend(base(&r.class).map(pk::pack_of));
        out.push(NAMES.to_string());
        out.extend(sources_of(&r.class).iter().map(|s| s.to_string()));
        out.extend(r.skins.iter().map(|(t, _)| tex_path(t)));
    }
    out
}

pub(crate) fn sources() -> Vec<String> {
    reads(&file::load().unwrap_or_default())
}

const READS: [(&str, &[&str]); 34] = [
    ("Enemy_C_Anubis", &["Model/Enemy_Anubis.Enemy_Anubis.bfres.zs", "Model/Enemy_Anubis_Animation.anim.bfres.zs"]),
    ("Enemy_C_BigOcto", &["Model/Enemy_MiddleBoss_BigOcto.Enemy_MiddleBoss_BigOcto.bfres.zs", "Model/Enemy_MiddleBoss_BigOcto_Animation.anim.bfres.zs"]),
    ("Enemy_C_BubbleBlue", &["Model/Enemy_Bubble.Enemy_Bubble.bfres.zs", "Model/Enemy_Bubble_Animation.anim.bfres.zs", "Model/Enemy_Bubble.anim.bfres.zs"]),
    ("Enemy_C_BubbleGreenBig", &["Model/Enemy_Bubble_Big.Enemy_Bubble_Big.bfres.zs", "Model/Enemy_Bubble_Big_Animation.anim.bfres.zs"]),
    ("Enemy_C_BubbleWhite", &["Model/Enemy_Bubble.Enemy_Bubble.bfres.zs", "Model/Enemy_Bubble_Animation.anim.bfres.zs", "Model/Enemy_Bubble.anim.bfres.zs"]),
    ("Enemy_C_Dodongo", &["Model/Enemy_Dodongo.Enemy_Dodongo.bfres.zs", "Model/Enemy_Dodongo_Animation.anim.bfres.zs"]),
    ("Enemy_C_FlareDancer", &["Model/Enemy_MiddleBoss_FlareDancer_Core.Enemy_MiddleBoss_FlareDancer_Core.bfres.zs", "Model/Enemy_MiddleBoss_FlareDancer_Core_Animation.anim.bfres.zs"]),
    ("Enemy_C_FloormasterMini", &["Model/Enemy_Floormaster_Little.Enemy_Floormaster_Little.bfres.zs", "Model/Enemy_Floormaster_Little_Animation.anim.bfres.zs", "Model/Enemy_Floormaster_Little.anim.bfres.zs"]),
    ("Enemy_C_GuayBoss", &["Model/Enemy_Guay.Enemy_Guay.bfres.zs", "Model/Enemy_Guay_Animation.anim.bfres.zs"]),
    ("Enemy_C_GuayFlock", &["Model/Enemy_Guay.Enemy_Guay.bfres.zs", "Model/Enemy_Guay_Animation.anim.bfres.zs"]),
    ("Enemy_C_KnuckleBlack", &["Model/Enemy_IronKnuckle_Silver.Enemy_IronKnuckle_Silver.bfres.zs", "Model/Enemy_Ironknuckle_Silver_Animation.anim.bfres.zs", "Model/Enemy_IronKnuckle_Silver.anim.bfres.zs"]),
    ("Enemy_C_KnuckleSilver", &["Model/Enemy_IronKnuckle_Silver.Enemy_IronKnuckle_Silver.bfres.zs", "Model/Enemy_Ironknuckle_Silver_Animation.anim.bfres.zs", "Model/Enemy_IronKnuckle_Silver.anim.bfres.zs"]),
    ("Enemy_C_KnuckleWhite", &["Model/Enemy_IronKnuckle_Silver.Enemy_IronKnuckle_Silver.bfres.zs", "Model/Enemy_Ironknuckle_Silver_Animation.anim.bfres.zs", "Model/Enemy_IronKnuckle_Silver.anim.bfres.zs"]),
    ("Enemy_C_Leever", &["Model/Enemy_Leever.Enemy_Leever.bfres.zs", "Model/Enemy_Leever_Animation.anim.bfres.zs"]),
    ("Enemy_C_LeeverGiant", &["Model/Enemy_Leever_Big.Enemy_Leever_Big.bfres.zs", "Model/Enemy_Leever_Animation.anim.bfres.zs"]),
    ("Enemy_C_MiddleBossLizalfos", &["Model/Enemy_Lizalfos.Enemy_Lizalfos.bfres.zs", "Model/Enemy_Lizalfos_Animation.anim.bfres.zs"]),
    ("Enemy_C_MoblinClub", &["Model/Enemy_Moblin_Club.Enemy_Moblin_Club.bfres.zs", "Model/Enemy_Moblin_Club_Animation.anim.bfres.zs"]),
    ("Enemy_C_MoblinSpear", &["Model/Enemy_Moblin.Enemy_Moblin.bfres.zs", "Model/Enemy_Moblin_Animation.anim.bfres.zs"]),
    ("Enemy_C_PoeBig", &["Model/Enemy_Poe_Big.Enemy_Poe_Big.bfres.zs", "Model/Enemy_Poe_Big_Animation.anim.bfres.zs"]),
    ("Enemy_C_PoeBlue", &["Model/Enemy_Poe_Beth.Enemy_Poe_Beth.bfres.zs", "Model/Enemy_Poe_Beth_Animation.anim.bfres.zs"]),
    ("Enemy_C_PoeFire", &["Model/Enemy_Poe_Hyrule.Enemy_Poe_Hyrule.bfres.zs", "Model/Enemy_Poe_Animation.anim.bfres.zs", "Model/Enemy_Poe_Hyrule_Animation.anim.bfres.zs", "Model/Enemy_Poe_Hyrule.anim.bfres.zs"]),
    ("Enemy_C_PoeFlat", &["Model/Enemy_Poe_Flat.Enemy_Poe_Flat.bfres.zs", "Model/Enemy_Poe_Sharp_Animation.anim.bfres.zs"]),
    ("Enemy_C_PoeGreen", &["Model/Enemy_Poe_Amy.Enemy_Poe_Amy.bfres.zs", "Model/Enemy_Poe_Amy_Animation.anim.bfres.zs"]),
    ("Enemy_C_PoeMeg", &["Model/Enemy_MiddleBoss_Poe_Meg.Enemy_MiddleBoss_Poe_Meg.bfres.zs", "Model/Enemy_MiddleBoss_Poe_Meg_Amimation.anim.bfres.zs"]),
    ("Enemy_C_PoeRed", &["Model/Enemy_Poe_Joelle.Enemy_Poe_Joelle.bfres.zs", "Model/Enemy_Poe_Joelle_Animation.anim.bfres.zs"]),
    ("Enemy_C_PoeSharp", &["Model/Enemy_Poe_Sharp.Enemy_Poe_Sharp.bfres.zs", "Model/Enemy_Poe_Sharp_Animation.anim.bfres.zs"]),
    ("Enemy_C_SkullKid", &["Model/Enemy_SkullKid.Enemy_SkullKid.bfres.zs", "Model/Enemy_SkullKid_Animation.anim.bfres.zs", "Model/Enemy_Skullkid_Npc_Animation.anim.bfres.zs", "Model/Enemy_SkullKid.anim.bfres.zs"]),
    ("Enemy_C_Skullfloortulla", &["Model/Enemy_Skullwalltula.Enemy_Skullwalltula.bfres.zs", "Model/Enemy_Skulltula_Gold_Animation.anim.bfres.zs", "Model/Enemy_Skullwalltula_Animation.anim.bfres.zs"]),
    ("Enemy_C_Stalchild", &["Model/Enemy_Stalchild.Enemy_Stalchild.bfres.zs", "Model/Enemy_Stalchild_Animation.anim.bfres.zs"]),
    ("Enemy_C_StalchildBig", &["Model/Enemy_Stalchild_Big.Enemy_Stalchild_Big.bfres.zs", "Model/Enemy_Stalchild_Animation.anim.bfres.zs"]),
    ("Enemy_C_Tailpasaran", &["Model/Enemy_Tailpasaran.Enemy_Tailpasaran.bfres.zs", "Model/Enemy_Tailpasaran_Animation.anim.bfres.zs"]),
    ("Enemy_C_TektiteBlue", &["Model/Enemy_Tektite_Blue.Enemy_Tektite_Blue.bfres.zs", "Model/Enemy_Tektite_Red_Animation.anim.bfres.zs"]),
    ("Enemy_C_TektiteRed", &["Model/Enemy_Tektite_Red.Enemy_Tektite_Red.bfres.zs", "Model/Enemy_Tektite_Red_Animation.anim.bfres.zs"]),
    ("Enemy_C_Wallmaster", &["Model/Enemy_Floormaster.Enemy_Floormaster.bfres.zs", "Model/Enemy_Floormaster_Animation.anim.bfres.zs", "Model/Enemy_Floormaster.anim.bfres.zs"]),
];

#[cfg(test)]
mod tests;
