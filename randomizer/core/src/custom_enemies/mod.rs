pub mod anchors;
pub mod anubis;
pub mod beamos;
pub mod big_octo;
pub mod bombchu_gibdo;
pub mod bongo_hand;
pub mod bubble;
pub mod darklink;
pub mod dead_hand;
pub mod dev_pack;
pub mod dodongo;
pub mod flare_dancer;
pub mod floormaster_mini;
pub mod gerudo;
pub mod gohma_laser;
pub mod guay;
pub mod gossip_missile;
pub mod hookshot_shock;
pub mod kamikaze_keese;
pub mod kit;
pub mod knuckles;
pub mod leevers;
pub mod likelike_sign;
pub mod likelike_storage;
pub mod mad_scrub;
pub mod middle_boss_lizalfos;
pub mod moblin_club;
pub mod moblin_spear;
pub mod pack;
pub mod poe;
pub mod readback;
pub mod skin;
pub mod skull_kid;
pub mod skullwalltula;
pub mod stalchild;
pub mod tailpasaran;
pub mod tektites;
pub mod titan_tektite;
pub mod volvagia;
pub mod volvagia_die;
pub mod wallmaster;

use crate::byml::Node;
use crate::error::Res;
use crate::fight::apply::StageRecord;
use crate::fight::extra::SkippedEntry;
use crate::fight::recipe::Layers;
use crate::modpack::Pack;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::staging::Out;

pub type Seen = fn(&mut Romfs, &[Out]) -> Res<Vec<&'static str>>;
pub type Writer = fn(&mut Romfs, &Pack, &mut Option<Rst>, &[&str], &Layers) -> Res<(usize, Vec<StageRecord>)>;

#[derive(Clone, Copy)]
pub enum Scan {
    Seen(Seen),
    Leevers,
}

#[derive(Clone, Copy)]
pub enum Write {
    Placed(Writer),
    Encounter(fn(&mut Romfs, &Pack, &mut Option<Rst>, &Layers) -> Res<(usize, Vec<StageRecord>)>),
}

pub struct Family {
    pub name: &'static str,
    pub base_of: pack::Base,
    pub sources: fn() -> Vec<String>,
    pub scan: Scan,
    pub write: Write,
}

fn packs(bases: &[&str]) -> Vec<String> {
    bases.iter().map(|b| pack::pack_of(b)).collect()
}

fn pairs(p: &[(&str, &str)]) -> Vec<String> {
    p.iter().map(|x| pack::pack_of(x.0)).collect()
}

fn write_tektites(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>, placed: &[&str], layers: &Layers) -> Res<(usize, Vec<StageRecord>)> {
    tektites::write(rf, pk, rst, &tektites::classes(placed), layers)
}

pub const FAMILIES: [Family; 28] = [
    Family { name: "leevers", base_of: leevers::base_of, sources: || vec![pack::pack_of(leevers::BASE), pack::pack_of(leevers::GIANT_BASE), leevers::GLOBAL.to_string()], scan: Scan::Leevers, write: Write::Placed(leevers::write) },
    Family { name: "tektites", base_of: tektites::base_of, sources: || pairs(&tektites::PAIRS), scan: Scan::Seen(tektites::placed), write: Write::Placed(write_tektites) },
    Family { name: "knuckles", base_of: knuckles::base_of, sources: || pairs(&knuckles::PAIRS), scan: Scan::Seen(knuckles::placed), write: Write::Placed(knuckles::write) },
    Family { name: "gerudo", base_of: gerudo::base_of, sources: gerudo::sources, scan: Scan::Seen(gerudo::placed), write: Write::Placed(gerudo::write) },
    Family { name: "darklink", base_of: darklink::base_of, sources: darklink::sources, scan: Scan::Seen(darklink::placed), write: Write::Placed(darklink::write) },
    Family { name: "dead_hand", base_of: dead_hand::base_of, sources: dead_hand::sources, scan: Scan::Seen(dead_hand::placed), write: Write::Placed(dead_hand::write) },
    Family { name: "anubis", base_of: anubis::base_of, sources: || packs(&[anubis::BASE]), scan: Scan::Seen(anubis::placed), write: Write::Placed(anubis::write) },
    Family { name: "bubble", base_of: bubble::base_of, sources: || pairs(&bubble::PAIRS), scan: Scan::Seen(bubble::placed), write: Write::Placed(bubble::write) },
    Family { name: "moblin_club", base_of: moblin_club::base_of, sources: || packs(&[moblin_club::BASE]), scan: Scan::Seen(moblin_club::placed), write: Write::Placed(moblin_club::write) },
    Family { name: "moblin_spear", base_of: moblin_spear::base_of, sources: || packs(&[moblin_spear::BASE_KIND]), scan: Scan::Seen(moblin_spear::placed), write: Write::Placed(moblin_spear::write) },
    Family { name: "poe", base_of: poe::base_of, sources: || pairs(&poe::PAIRS), scan: Scan::Seen(poe::placed), write: Write::Placed(poe::write) },
    Family { name: "stalchild", base_of: stalchild::base_of, sources: || pairs(&stalchild::PAIRS), scan: Scan::Seen(stalchild::placed), write: Write::Placed(stalchild::write) },
    Family { name: "wallmaster", base_of: wallmaster::base_of, sources: || vec![pack::pack_of(wallmaster::BASE), wallmaster::RETURN_FLOW.to_string()], scan: Scan::Seen(wallmaster::placed), write: Write::Placed(wallmaster::write) },
    Family { name: "guay", base_of: guay::base_of, sources: || packs(&[guay::FLOCK_BASE, guay::BOSS_BASE]), scan: Scan::Seen(guay::placed), write: Write::Placed(guay::write) },
    Family { name: "skull_kid", base_of: skull_kid::base_of, sources: || vec![pack::pack_of(skull_kid::BASE), skull_kid::DEATH_PROC.to_string()], scan: Scan::Seen(skull_kid::placed), write: Write::Placed(skull_kid::write) },
    Family { name: "big_octo", base_of: big_octo::base_of, sources: || vec![pack::pack_of(big_octo::BASE), big_octo::REACT_TABLE.to_string()], scan: Scan::Seen(big_octo::placed), write: Write::Placed(big_octo::write) },
    Family { name: "flare_dancer", base_of: flare_dancer::base_of, sources: || packs(&[flare_dancer::BASE]), scan: Scan::Seen(flare_dancer::placed), write: Write::Placed(flare_dancer::write) },
    Family { name: "middle_boss_lizalfos", base_of: middle_boss_lizalfos::base_of, sources: || packs(&[middle_boss_lizalfos::BASE]), scan: Scan::Seen(middle_boss_lizalfos::placed), write: Write::Placed(middle_boss_lizalfos::write) },
    Family {
        name: "beamos",
        base_of: |g| (g == beamos::CLASS).then_some(beamos::BASE),
        sources: || vec![pack::pack_of(beamos::BASE), beamos::MODEL_SRC.to_string(), beamos::BODY_TEX_SRC.to_string(), beamos::MECHA_TEX_SRC.to_string(), beamos::SHADER_NAMES.to_string()],
        scan: Scan::Seen(beamos::placed),
        write: Write::Encounter(beamos::write),
    },
    Family {
        name: "floormaster_mini",
        base_of: |g| (g == floormaster_mini::CLASS).then_some(floormaster_mini::BASE),
        sources: || packs(&[floormaster_mini::BASE]),
        scan: Scan::Seen(floormaster_mini::placed),
        write: Write::Encounter(floormaster_mini::write),
    },
    Family { name: "dodongo", base_of: dodongo::base_of, sources: dodongo::sources, scan: Scan::Seen(dodongo::placed), write: Write::Placed(dodongo::write) },
    Family { name: "titan_tektite", base_of: titan_tektite::base_of, sources: || packs(&[titan_tektite::BASE]), scan: Scan::Seen(titan_tektite::placed), write: Write::Placed(titan_tektite::write) },
    Family { name: "bombchu_gibdo", base_of: bombchu_gibdo::base_of, sources: || packs(&[bombchu_gibdo::BASE]), scan: Scan::Seen(bombchu_gibdo::placed), write: Write::Placed(bombchu_gibdo::write) },
    Family { name: "kamikaze_keese", base_of: kamikaze_keese::base_of, sources: kamikaze_keese::sources, scan: Scan::Seen(kamikaze_keese::placed), write: Write::Placed(kamikaze_keese::write) },
    Family { name: "bongo_hand", base_of: bongo_hand::base_of, sources: bongo_hand::sources, scan: Scan::Seen(bongo_hand::placed), write: Write::Placed(bongo_hand::write) },
    Family { name: "gossip_missile", base_of: gossip_missile::base_of, sources: gossip_missile::sources, scan: Scan::Seen(gossip_missile::placed), write: Write::Placed(gossip_missile::write) },
    Family { name: "skullwalltula", base_of: skullwalltula::base_of, sources: skullwalltula::sources, scan: Scan::Seen(skullwalltula::placed), write: Write::Placed(skullwalltula::write) },
    Family { name: "tailpasaran", base_of: tailpasaran::base_of, sources: || packs(&[tailpasaran::BASE]), scan: Scan::Seen(tailpasaran::placed), write: Write::Placed(tailpasaran::write) },
];

pub fn base_of(g: &str) -> Option<&'static str> {
    FAMILIES.iter().find_map(|f| (f.base_of)(g))
}

pub fn origin(g: &str) -> &str {
    base_of(g).unwrap_or(g)
}

pub fn sources() -> Vec<String> {
    let mut out: Vec<String> = volvagia::sources();
    out.extend(gohma_laser::sources());
    out.extend(likelike_storage::sources());
    for f in &FAMILIES {
        out.extend((f.sources)());
    }
    out.extend(skin::sources());
    out.extend(hookshot_shock::sources());
    out
}

pub fn names() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = knuckles::copies();
    v.push(gerudo::CLASS);
    v.push(darklink::CLASS);
    v
}

pub fn shape(g: &str) -> Option<Vec<(String, Node)>> {
    if knuckles::base_of(g).is_some() {
        Some(knuckles::shape())
    } else if gerudo::base_of(g).is_some() {
        Some(gerudo::shape())
    } else {
        None
    }
}

pub struct Placed {
    found: Vec<Vec<&'static str>>,
}

impl Placed {
    pub fn actors(&self, encounters: bool) -> Vec<(String, &'static str)> {
        let mut out: Vec<(String, &'static str)> = Vec::new();
        for (f, placed) in FAMILIES.iter().zip(&self.found) {
            match f.write {
                Write::Placed(_) => {
                    for &a in placed {
                        if let Some(b) = (f.base_of)(a) {
                            out.push((a.to_string(), b));
                        }
                    }
                }
                Write::Encounter(_) => {
                    if encounters || !placed.is_empty() {
                        if f.name == "beamos" {
                            out.push((beamos::CLASS.to_string(), beamos::BASE));
                        } else if f.name == "floormaster_mini" {
                            out.push((floormaster_mini::CLASS.to_string(), floormaster_mini::BASE));
                        }
                    }
                }
            }
        }
        out
    }
}

pub fn scan_placed(rf: &mut Romfs, late: &[Out], giant: bool, swapped_leevers: bool) -> Res<Placed> {
    let mut found: Vec<Vec<&'static str>> = Vec::with_capacity(FAMILIES.len());
    for f in &FAMILIES {
        found.push(match f.scan {
            Scan::Seen(seen) => seen(rf, late)?,
            Scan::Leevers => leevers::classes_placed(rf, late, giant, swapped_leevers)?,
        });
    }
    Ok(Placed { found })
}

pub const IN_PLACE_RECIPES: &[(&str, &str)] = &[
    ("Enemy_Amos", include_str!("../../../../data/behaviors/Enemy_Amos.json")),
    ("Enemy_Amos_AlwaysRespawn", include_str!("../../../../data/behaviors/Enemy_Amos_AlwaysRespawn.json")),
    ("Enemy_Anubis", include_str!("../../../../data/behaviors/Enemy_Anubis.json")),
    ("Enemy_Biri", include_str!("../../../../data/behaviors/Enemy_Biri.json")),
    ("Enemy_Dekubaba", include_str!("../../../../data/behaviors/Enemy_Dekubaba.json")),
    ("Enemy_Dekubaba_Withered", include_str!("../../../../data/behaviors/Enemy_Dekubaba_Withered.json")),
    ("Enemy_Dinolfos", include_str!("../../../../data/behaviors/Enemy_Dinolfos.json")),
    ("Enemy_Dodongo", include_str!("../../../../data/behaviors/Enemy_Dodongo.json")),
    ("Enemy_DungeonBoss_Ganon", include_str!("../../../../data/behaviors/Enemy_DungeonBoss_Ganon.json")),
    ("Enemy_DungeonBoss_Twinrova", include_str!("../../../../data/behaviors/Enemy_DungeonBoss_Twinrova.json")),
    ("Enemy_DungeonBoss_Volvagia", include_str!("../../../../data/behaviors/Enemy_DungeonBoss_Volvagia.json")),
    ("Enemy_Freezard", include_str!("../../../../data/behaviors/Enemy_Freezard.json")),
    ("Enemy_Gibdo", include_str!("../../../../data/behaviors/Enemy_Gibdo.json")),
    ("Enemy_IronKnuckle_Black", include_str!("../../../../data/behaviors/Enemy_IronKnuckle_Black.json")),
    ("Enemy_IronKnuckle_Silver", include_str!("../../../../data/behaviors/Enemy_IronKnuckle_Silver.json")),
    ("Enemy_IronKnuckle_White", include_str!("../../../../data/behaviors/Enemy_IronKnuckle_White.json")),
    ("Enemy_Keese", include_str!("../../../../data/behaviors/Enemy_Keese.json")),
    ("Enemy_Keese_Fire", include_str!("../../../../data/behaviors/Enemy_Keese_Fire.json")),
    ("Enemy_Keese_Ice", include_str!("../../../../data/behaviors/Enemy_Keese_Ice.json")),
    ("Enemy_LikeLike", include_str!("../../../../data/behaviors/Enemy_LikeLike.json")),
    ("Enemy_Lizalfos", include_str!("../../../../data/behaviors/Enemy_Lizalfos.json")),
    ("Enemy_MiddleBoss_BigOcto", include_str!("../../../../data/behaviors/Enemy_MiddleBoss_BigOcto.json")),
    ("Enemy_MiddleBoss_DarkLink", include_str!("../../../../data/behaviors/Enemy_MiddleBoss_DarkLink.json")),
    ("Enemy_MiddleBoss_GerudoThief", include_str!("../../../../data/behaviors/Enemy_MiddleBoss_GerudoThief.json")),
    ("Enemy_MiddleBoss_GerudoThief_02", include_str!("../../../../data/behaviors/Enemy_MiddleBoss_GerudoThief_02.json")),
    ("Enemy_MiddleBoss_GerudoThief_03", include_str!("../../../../data/behaviors/Enemy_MiddleBoss_GerudoThief_03.json")),
    ("Enemy_MiddleBoss_GerudoThief_04", include_str!("../../../../data/behaviors/Enemy_MiddleBoss_GerudoThief_04.json")),
    ("Enemy_MiddleBoss_Lizalfos", include_str!("../../../../data/behaviors/Enemy_MiddleBoss_Lizalfos.json")),
    ("Enemy_Moblin", include_str!("../../../../data/behaviors/Enemy_Moblin.json")),
    ("Enemy_Moblin_Club", include_str!("../../../../data/behaviors/Enemy_Moblin_Club.json")),
    ("Enemy_ReDead", include_str!("../../../../data/behaviors/Enemy_ReDead.json")),
    ("Enemy_ShellBlade", include_str!("../../../../data/behaviors/Enemy_ShellBlade.json")),
    ("Enemy_SkullKid", include_str!("../../../../data/behaviors/Enemy_SkullKid.json")),
    ("Enemy_Skulltula", include_str!("../../../../data/behaviors/Enemy_Skulltula.json")),
    ("Enemy_Skulltula_Truth", include_str!("../../../../data/behaviors/Enemy_Skulltula_Truth.json")),
    ("Enemy_Stalchild", include_str!("../../../../data/behaviors/Enemy_Stalchild.json")),
    ("Enemy_Stalchild_Big", include_str!("../../../../data/behaviors/Enemy_Stalchild_Big.json")),
    ("Enemy_Stalfos", include_str!("../../../../data/behaviors/Enemy_Stalfos.json")),
    ("Enemy_Tektite_Blue", include_str!("../../../../data/behaviors/Enemy_Tektite_Blue.json")),
    ("Enemy_Tektite_Red", include_str!("../../../../data/behaviors/Enemy_Tektite_Red.json")),
    ("Enemy_Wolfos", include_str!("../../../../data/behaviors/Enemy_Wolfos.json")),
    ("Enemy_Wolfos_White", include_str!("../../../../data/behaviors/Enemy_Wolfos_White.json")),
];

pub fn shipped_in_place() -> Res<Vec<crate::fight::recipe::Recipe>> {
    let mut out: Vec<crate::fight::recipe::Recipe> = Vec::new();
    for &(enemy, raw) in IN_PLACE_RECIPES {
        let r: crate::fight::recipe::Recipe = crate::fight::recipe::parse(raw)
            .map_err(|e| crate::error::Error::Msg(format!("in-place recipe {enemy}: {e}")))?;
        out.push(r);
    }
    Ok(out)
}

pub fn donor_sources() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for r in shipped_in_place().unwrap_or_default() {
        for values in r.enhanced.iter().filter_map(|c| c.get("values")) {
            for key in ["donor_actor", "donor_projectile"] {
                out.extend(values.get(key).and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(pack::pack_of));
            }
            if ["elink_user", "charge_fx"].iter().any(|k| values.get(k).and_then(|v| v.as_str()).is_some_and(|u| !u.is_empty())) {
                out.push(crate::difficulty::elink::FILE.to_string());
            }
        }
    }
    out
}

pub fn has_consumer(enemy: &str) -> bool {
    base_of(enemy).is_some()
        || IN_PLACE_RECIPES.iter().any(|(e, _)| *e == enemy)
        || enemy == volvagia::CLASS
        || enemy == likelike_storage::CLASS
        || enemy == gohma_laser::CLASS
}

#[allow(clippy::too_many_arguments)]
pub fn write_placed_records(
    rf: &mut Romfs,
    pk: &Pack,
    rst: &mut Option<Rst>,
    p: &Placed,
    encounters: bool,
    layers: &Layers,
    strict: bool,
    skipped: &mut Vec<SkippedEntry>,
    warnings: &mut Vec<String>,
) -> Res<(usize, Vec<(StageRecord, Vec<String>)>)> {
    let mut extra: usize = 0;
    let mut records: Vec<(StageRecord, Vec<String>)> = Vec::new();
    for (f, placed) in FAMILIES.iter().zip(&p.found) {
        match f.write {
            Write::Placed(w) => {
                if placed.is_empty() {
                    continue;
                }
                match w(rf, pk, rst, placed, layers) {
                    Ok((n, recs)) => {
                        extra += n;
                        let applied: Vec<String> = crate::fight::standalone::active_layers(layers.enhanced, layers.multiplayer);
                        for rec in recs {
                            records.push((rec, applied.clone()));
                        }
                    }
                    Err(e) => {
                        if strict || !layers.multiplayer {
                            return Err(e);
                        }
                        for &actor in placed {
                            let base: &str = (f.base_of)(actor).unwrap_or(actor);
                            let ((n, recs), applied): ((usize, Vec<StageRecord>), Vec<String>) =
                                crate::fight::standalone::write_clone_with_fallback(
                                    actor,
                                    base,
                                    layers,
                                    strict,
                                    skipped,
                                    warnings,
                                    |l| w(rf, pk, rst, &[actor], l),
                                )?;
                            extra += n;
                            for rec in recs {
                                records.push((rec, applied.clone()));
                            }
                        }
                    }
                }
            }
            Write::Encounter(w) => {
                if encounters || !placed.is_empty() {
                    let (actor, base): (&str, &str) = if f.name == "beamos" {
                        (beamos::CLASS, beamos::BASE)
                    } else {
                        (floormaster_mini::CLASS, floormaster_mini::BASE)
                    };
                    let ((n, recs), applied): ((usize, Vec<StageRecord>), Vec<String>) =
                        crate::fight::standalone::write_clone_with_fallback(
                            actor,
                            base,
                            layers,
                            strict,
                            skipped,
                            warnings,
                            |l| w(rf, pk, rst, l),
                        )?;
                    extra += n;
                    for rec in recs {
                        records.push((rec, applied.clone()));
                    }
                }
            }
        }
    }
    Ok((extra, records))
}

pub fn write_placed_with(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>, p: &Placed, encounters: bool, layers: &Layers) -> Res<usize> {
    let mut skipped: Vec<SkippedEntry> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    write_placed_records(rf, pk, rst, p, encounters, layers, true, &mut skipped, &mut warnings).map(|x| x.0)
}

pub fn write_placed(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>, p: &Placed, opts: &crate::difficulty::Opts) -> Res<usize> {
    let layers: Layers = Layers::enhanced(opts.enhance_enemies.enabled);
    write_placed_with(rf, pk, rst, p, opts.encounters, &layers)
}

pub fn snapshot_bases(rf: &mut Romfs, pk: &Pack, actors: &[&str]) -> Res<pack::PackSnapshot> {
    let root: std::path::PathBuf = pk.work.join("romfs");
    pack::PackSnapshot::capture_work(rf, &root, actors)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_copy_kind_names_its_base_and_its_placement_keys() {
        let all: Vec<&str> = names();
        assert_eq!(all.len(), 5);
        for c in &all {
            let b: &str = base_of(c).unwrap();
            assert_eq!(origin(c), b);
            assert_eq!(origin(b), b);
            assert_eq!(shape(c).is_some_and(|s| !s.is_empty()), *c != darklink::CLASS, "{c}");
        }
        assert_eq!(origin(darklink::CLASS), darklink::BASE);
        assert_eq!(origin(gerudo::CLASS), gerudo::BASE);
        assert_eq!(shape(gerudo::CLASS), Some(gerudo::shape()));
        assert_eq!(shape("Enemy_Wolfos"), None);
    }

    #[test]
    fn the_families_are_listed_once_each_in_the_order_they_are_written() {
        let names: Vec<&str> = FAMILIES.iter().map(|f| f.name).collect();
        let want: [&str; 28] = [
            "leevers",
            "tektites",
            "knuckles",
            "gerudo",
            "darklink",
            "dead_hand",
            "anubis",
            "bubble",
            "moblin_club",
            "moblin_spear",
            "poe",
            "stalchild",
            "wallmaster",
            "guay",
            "skull_kid",
            "big_octo",
            "flare_dancer",
            "middle_boss_lizalfos",
            "beamos",
            "floormaster_mini",
            "dodongo",
            "titan_tektite",
            "bombchu_gibdo",
            "kamikaze_keese",
            "bongo_hand",
            "gossip_missile",
            "skullwalltula",
            "tailpasaran",
        ];
        assert_eq!(names, want);
        let late: Vec<&str> = FAMILIES.iter().filter(|f| matches!(f.write, Write::Encounter(_))).map(|f| f.name).collect();
        assert_eq!(late, vec!["beamos", "floormaster_mini"]);
        let own: Vec<&str> = FAMILIES.iter().filter(|f| matches!(f.scan, Scan::Leevers)).map(|f| f.name).collect();
        assert_eq!(own, vec!["leevers"]);
    }

    #[test]
    fn every_custom_kind_belongs_to_one_family_so_the_order_of_the_list_never_picks_the_base() {
        let d: &crate::enemy_rando::data::Data = crate::enemy_rando::data::data().unwrap();
        let alone: [&str; 2] = [volvagia::CLASS, likelike_storage::CLASS];
        let mut seen: usize = 0;
        for k in d.kinds.values().filter(|k| k.source == crate::enemy_rando::data::Source::Custom) {
            let owners: Vec<&Family> = FAMILIES.iter().filter(|f| (f.base_of)(&k.id).is_some()).collect();
            if alone.contains(&k.id.as_str()) {
                assert!(owners.is_empty(), "{}", k.id);
                assert_eq!(base_of(&k.id), None);
                continue;
            }
            assert_eq!(owners.len(), 1, "{}", k.id);
            assert_eq!(base_of(&k.id), (owners[0].base_of)(&k.id), "{}", k.id);
            assert_eq!(base_of(origin(&k.id)), None, "{}", k.id);
            assert!((owners[0].sources)().contains(&pack::pack_of(origin(&k.id))), "{}", k.id);
            seen += 1;
        }
        assert!(seen >= 34, "{seen}");
        assert_eq!(base_of(beamos::CLASS), Some(beamos::BASE));
        assert_eq!(base_of(floormaster_mini::CLASS), Some(floormaster_mini::BASE));
        assert_eq!(base_of("Enemy_Keese"), None);
    }

    #[test]
    fn the_sources_are_those_of_every_family_of_volvagia_and_of_the_storage_like_like() {
        let all: Vec<String> = sources();
        let mut n: usize = 0;
        for f in &FAMILIES {
            let own: Vec<String> = (f.sources)();
            assert!(!own.is_empty(), "{}", f.name);
            assert!(own.iter().all(|s| all.contains(s)), "{}", f.name);
            n += own.len();
        }
        let v: Vec<String> = volvagia::sources();
        assert!(v.iter().all(|s| all.contains(s)));
        let g: Vec<String> = gohma_laser::sources();
        assert!(g.iter().all(|s| all.contains(s)));
        let l: Vec<String> = likelike_storage::sources();
        assert!(l.iter().all(|s| all.contains(s)));
        let sk: Vec<String> = skin::sources();
        assert!(sk.iter().all(|s| all.contains(s)));
        let hs: Vec<String> = hookshot_shock::sources();
        assert!(hs.iter().all(|s| all.contains(s)));
        assert_eq!(all.len(), n + v.len() + g.len() + l.len() + sk.len() + hs.len());
        assert!(all.contains(&leevers::GLOBAL.to_string()) && all.contains(&beamos::MODEL_SRC.to_string()) && all.contains(&skull_kid::DEATH_PROC.to_string()));
    }

    #[test]
    fn nothing_placed_writes_nothing_and_the_leever_gate_is_seen_without_a_scan() {
        let dir: std::path::PathBuf = std::env::temp_dir().join(format!("ootrr_custom_enemy_families_{}", std::process::id()));
        let mut rf: Romfs = Romfs::bare(&dir);
        let pk: Pack = Pack { root: dir.join("root"), work: dir.join("work") };
        let mut rst: Option<Rst> = None;
        let none: Placed = scan_placed(&mut rf, &[], false, false).unwrap();
        assert_eq!(none.found.len(), FAMILIES.len());
        assert!(none.found.iter().all(|v| v.is_empty()));
        let mut opts: crate::difficulty::Opts = crate::difficulty::Opts::default();
        assert_eq!(write_placed(&mut rf, &pk, &mut rst, &none, &opts).unwrap(), 0);
        assert!(rst.is_none() && !dir.exists());
        let at: usize = FAMILIES.iter().position(|f| f.name == "leevers").unwrap();
        let giant: Placed = scan_placed(&mut rf, &[], true, false).unwrap();
        assert_eq!(giant.found[at], vec![leevers::SMALL_CLASS, leevers::GIANT_CLASS]);
        let swapped: Placed = scan_placed(&mut rf, &[], false, true).unwrap();
        assert_eq!(swapped.found[at], vec![leevers::SMALL_CLASS]);
        assert_eq!(swapped.found.iter().filter(|v| !v.is_empty()).count(), 1);
        opts.encounters = true;
        assert!(write_placed(&mut rf, &pk, &mut rst, &none, &opts).is_err());
    }

    #[test]
    fn a_map_holding_only_a_sized_clone_still_builds_its_custom_base_pack() {
        use crate::byml::Byml;
        use crate::difficulty::size_data::{table, SizeSpec, SizeTable, Tier};

        let mut rf: Romfs = Romfs::bare(&std::env::temp_dir().join("ootrr_custom_enemy_sized_scan_no_game"));
        let t: &SizeTable = table().unwrap();
        let mut seen: usize = 0;
        for (kind, tiers) in t.kinds.iter().filter(|(k, _)| k.starts_with("Enemy_C_")) {
            for (tier, spec) in tiers.iter() {
                let s: &SizeSpec = spec;
                assert_ne!(*tier, Tier::M);
                let actor: Node = Node::Map(vec![("Gyaml".to_string(), Node::Str(s.actor.clone()))]);
                let raw: Vec<u8> = Byml { root: Node::Map(vec![("Actors".to_string(), Node::Arr(vec![actor]))]), version: 7, big: false }.write().unwrap();
                let out: Out = Out { path: "Banc/Test/Test_Static.bcett.byml.zs".to_string(), old: 0, new: raw.len(), z: crate::zs::compress_raw(&raw, None).unwrap() };
                let p: Placed = scan_placed(&mut rf, &[out], false, false).unwrap();
                let hit: bool = p.found.iter().flatten().any(|c| *c == kind.as_str());
                assert!(hit, "a map holding only {} does not build the {kind} pack it is cloned from", s.actor);
                seen += 1;
            }
        }
        assert!(seen >= 100, "{seen}");
    }

    #[test]
    fn no_custom_enemy_reads_an_environment_variable_outside_tests() {
        use std::fs;
        use std::path::{Path as P, PathBuf as PB};

        fn walk(dir: &P, out: &mut Vec<PB>) {
            for e in fs::read_dir(dir).unwrap() {
                let p: PB = e.unwrap().path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    out.push(p);
                }
            }
        }

        let dir: PB = P::new(env!("CARGO_MANIFEST_DIR")).join("src/custom_enemies");
        let mut files: Vec<PB> = Vec::new();
        walk(&dir, &mut files);
        assert!(files.len() >= 20, "{}", files.len());
        let needle: String = ["env", "::var"].concat();
        for f in &files {
            let text: String = fs::read_to_string(f).unwrap();
            let shipped: &str = text.split("#[cfg(test)]").next().unwrap();
            assert!(!shipped.contains(&needle), "{} reads an environment variable outside its tests", f.display());
        }
    }

    #[test]
    fn feat_every_shipped_recipe_with_layers_has_a_consumer() {
        use std::fs;
        use std::path::{Path as P, PathBuf as PB};

        let dir: PB = P::new(env!("CARGO_MANIFEST_DIR")).join("../../data/behaviors");
        let mut checked: usize = 0;
        let mut layered: usize = 0;
        for entry in fs::read_dir(&dir).unwrap() {
            let p: PB = entry.unwrap().path();
            if !p.extension().is_some_and(|x| x == "json") {
                continue;
            }
            let text: String = fs::read_to_string(&p).unwrap();
            let r: crate::fight::recipe::Recipe = crate::fight::recipe::parse(&text).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            checked += 1;
            if !r.enhanced.is_empty() || !r.multiplayer.is_empty() {
                layered += 1;
                assert!(has_consumer(&r.enemy), "{} has layered edits but no custom_enemies consumer", r.enemy);
            }
        }
        assert!(checked >= 40, "{checked}");
        assert!(layered >= 1, "{layered}");
    }

    #[test]
    fn feat_custom_enemy_writers_do_not_abort_on_noop_notes() {
        use std::fs;
        use std::path::{Path as P, PathBuf as PB};

        let dir: PB = P::new(env!("CARGO_MANIFEST_DIR")).join("src/custom_enemies");
        let mut count: usize = 0;
        for entry in fs::read_dir(&dir).unwrap() {
            let p: PB = entry.unwrap().path();
            if !p.extension().is_some_and(|x| x == "rs") {
                continue;
            }
            let text: String = fs::read_to_string(&p).unwrap();
            let shipped: &str = text.split("#[cfg(test)]").next().unwrap();
            assert!(!shipped.contains("unexpected notes"), "{} still aborts on non-fatal notes", p.display());
            count += 1;
        }
        assert!(count >= 25, "{count}");
    }
}
