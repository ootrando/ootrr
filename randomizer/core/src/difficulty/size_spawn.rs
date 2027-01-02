use std::collections::BTreeSet as Set;
use std::path::PathBuf as PB;

use crate::ainb::build::Spec as Sp;
use crate::ainb::{self as ai, Ainb as Ab, Plug as Pg};
use crate::byml::{Byml as By, Node as Nd};
use crate::custom_enemies::pack as pk;
use crate::difficulty::backup::{flag, switch, IDLE};
use crate::difficulty::hook;
use crate::difficulty::minions as mn;
use crate::difficulty::size_data::{sized_actor_name, SizeTable as ST, Tier as Tr};
use crate::difficulty::size_place as sp;
use crate::difficulty::size_shapes::work;
use crate::difficulty::spawn::{CREATE, DEPENDENCY, HELD, PARALLEL, RANDOM};
use crate::error::{Error as E, Res};
use crate::flow_locations::dict_id;
use crate::modpack::Pack as MP;
use crate::murmur::murmur3_32;
use crate::pickup_pack::rows::ACTOR_INFO;
use crate::pickup_pack::sizes::{file_size, pack_size};
use crate::pickup_pack::PACK_DICT;
use crate::romfs::Romfs as Rf;
use crate::rsizetable::{self, Rst};
use crate::sarc::{self as sa, Entry as En};
use crate::staging::Out as Ot;
use crate::zs;

pub const VALID_LINK: &str = "QueryActorHolderIsValidActorLink";
pub const READY_STATE: &str = "QueryActorHolderIsReadyState";
pub const ENABLE_CANCEL_SLEEP: &str = "QueryActorHolderIsEnableCancelSleep";
pub const HOLDER_REF: &str = "ActorHolderRef";
pub const BSA_REF: &str = "BSARef";
pub const UTIL_KEY: &str = "UtilityAinPath";
pub const GOHMA_SUMMON: &str = "AI/DungeonBossGohma_CircleMoveAndSummonLarva.actionseq.root.ainb";
pub const GOHMA_CREATE_NODE: usize = 14;
pub const GOHMA_CREATE_PARENT: usize = 18;
pub const GOHMA_CREATE_CLASS: &str = "OneShotActorHolderTryRequestCreateActor";
pub const EGG_PACK: &str = "Pack/Actor/Enemy_Gohma_Egg.pack.zs";
pub const BOSS_EGG_PACK: &str = "Pack/Actor/Enemy_DungeonBoss_Gohma_Egg.pack.zs";
pub const EGG_HOLDER: &str = "Component/ActorHolderParam/Enemy_Gohma_Egg.game__component__ActorHolderParam.bgyml";
pub const EGG_AI: &str = "AI/Enemy_Gohma_Egg.root.ainb";
pub const FLOOR_TRUTH_PACK: &str = "Pack/Actor/Enemy_Floormaster_Truth.pack.zs";
pub const FLOOR_UTIL_SRC: &str = "AI/Enemy_Floormaster.utility.root.ainb";
pub const FLOOR_TRUTH_UTIL: &str = "AI/Enemy_Floormaster_Truth.utility.root.ainb";
pub const FLOOR_TRUTH_UTIL_TITLE: &str = "Enemy_Floormaster_Truth.utility.root";
pub const FLOOR_TRUTH_UTIL_WORK: &str = "Work/AI/Root/Enemy/Enemy_Floormaster_Truth.utility.root.ain";
pub const FLOOR_BSA_SRC: &str = "Component/BSAParam/Enemy_Floormaster.game__component__BSAParam.bgyml";
pub const FLOOR_TRUTH_BSA: &str = "Component/BSAParam/Enemy_Floormaster_Truth.game__component__BSAParam.bgyml";
pub const FLOOR_TRUTH_HOLDER: &str = "Component/ActorHolderParam/Enemy_Floormaster_Truth.game__component__ActorHolderParam.bgyml";
pub const FLOOR_TRUTH_ACTOR: &str = "Actor/Enemy_Floormaster_Truth.engine__actor__ActorParam.bgyml";
pub const BARINADE_PACK: &str = "Pack/Actor/Enemy_DungeonBoss_Barinade.pack.zs";
pub const BARINADE_HOLDER: &str = "Component/ActorHolderParam/Enemy_DungeonBoss_Barinade.game__component__ActorHolderParam.bgyml";
pub const BARINADE_CHILD: &str = "Enemy_DungeonBoss_Barinade_Jellyfish";
pub const BARINADE_KEYS: [&str; 2] = ["JellyfishFirst", "JellyfishSecond"];
pub const BARINADE_TIERS: [Tr; 3] = [Tr::S, Tr::M, Tr::L];
pub const PEAHAT_PACKS: [&str; 2] = ["Pack/Actor/Enemy_Peahat.pack.zs", "Pack/Actor/Enemy_Peahat_AircraftCarrier.pack.zs"];
pub const PEAHAT_SHOOTER: &str = "Component/ShooterParam/Enemy_Peahat.game__component__ShooterParam.bgyml";
pub const PEAHAT_BB: &str = "Component/Blackboard/BlackboardParamTable/Enemy_Peahat.engine__component__BlackboardParamTable.bgyml";
pub const PEAHAT_BB_KEY: &str = "OotrrPeahatActor";
pub const PEAHAT_MODULES: [(&str, usize, usize, usize); 3] = [
    ("AI/Enemy_Peahat.action.Boomerang.module.ainb", 28, 29, 30),
    ("AI/Enemy_Peahat.action.Floating.module.ainb", 31, 32, 33),
    ("AI/Enemy_Peahat.action.SmallHit.module.ainb", 3, 4, 5),
];
pub const SET_STR: &str = "ExecuteBlackboardSetString";
pub const GET_STR: &str = "QueryBlackboardGetString";
pub const SHOOT_PREPARE: &str = "ExecuteShooterPrepare";
pub const SHOOT_FIRE: &str = "OneShotShooterShoot";
const CHUNK: usize = 6;

#[derive(Clone, Copy, Debug)]
pub struct HolderSpawn {
    pub pack: &'static str,
    pub holder: &'static str,
    pub key: &'static str,
    pub graph: &'static str,
    pub child: &'static str,
    pub max: i32,
}

pub const UTILITY_SPAWNS: [HolderSpawn; 4] = [
    HolderSpawn {
        pack: "Pack/Actor/Enemy_Bari.pack.zs",
        holder: "Component/ActorHolderParam/Enemy_Bari.game__component__ActorHolderParam.bgyml",
        key: "Biri",
        graph: "AI/Enemy_Bari.utility.root.ainb",
        child: "Enemy_Biri",
        max: 3,
    },
    HolderSpawn {
        pack: "Pack/Actor/Enemy_Floormaster.pack.zs",
        holder: "Component/ActorHolderParam/Enemy_Floormaster.game__component__ActorHolderParam.bgyml",
        key: "Little",
        graph: "AI/Enemy_Floormaster.utility.root.ainb",
        child: "Enemy_Floormaster_Little",
        max: 3,
    },
    HolderSpawn {
        pack: "Pack/Actor/Enemy_DungeonBoss_Dodongo.pack.zs",
        holder: "Component/ActorHolderParam/Enemy_DungeonBoss_Dodongo.game__component__ActorHolderParam.bgyml",
        key: "SpawnBabyDodongo",
        graph: "AI/Enemy_DungeonBoss_Dodongo.utility.root.ainb",
        child: "Enemy_DungeonBoss_Dodongo_SpawnBabyDodongo",
        max: 10,
    },
    HolderSpawn {
        pack: "Pack/Actor/Enemy_MiddleBoss_BigOcto.pack.zs",
        holder: "Component/ActorHolderParam/Enemy_MiddleBoss_BigOcto.game__component__ActorHolderParam.bgyml",
        key: "Shabom",
        graph: "AI/Enemy_MiddleBoss_BigOcto.utility.root.ainb",
        child: "Enemy_Shabom_BigOctoChild",
        max: 24,
    },
];

pub const GOHMA_BOSS_PACK: &str = "Pack/Actor/Enemy_DungeonBoss_Gohma.pack.zs";
pub const GOHMA_BOSS_HOLDER: &str = "Component/ActorHolderParam/Enemy_DungeonBoss_Gohma.game__component__ActorHolderParam.bgyml";
pub const GOHMA_BOSS_KEY: &str = "Egg";
pub const GOHMA_BOSS_CHILD: &str = "Enemy_DungeonBoss_Gohma_Egg";
pub const GOHMA_LARVA_CHILD: &str = "Enemy_Gohma_Larva";
pub const FLOOR_TRUTH_CHILD: &str = "Enemy_Floormaster_Little_Truth";
pub const PEAHAT_CHILD: &str = "Enemy_Peahat_Larva";

pub const ALL_CHILDREN: [&str; 9] = [
    "Enemy_Gohma_Larva",
    "Enemy_Biri",
    "Enemy_Floormaster_Little",
    "Enemy_Floormaster_Little_Truth",
    "Enemy_Peahat_Larva",
    "Enemy_DungeonBoss_Gohma_Egg",
    "Enemy_DungeonBoss_Dodongo_SpawnBabyDodongo",
    "Enemy_DungeonBoss_Barinade_Jellyfish",
    "Enemy_Shabom_BigOctoChild",
];

pub fn sources() -> Vec<String> {
    let mut out: Set<String> = Set::new();
    for s in UTILITY_SPAWNS {
        out.insert(s.pack.to_string());
    }
    for p in [EGG_PACK, BOSS_EGG_PACK, GOHMA_BOSS_PACK, FLOOR_TRUTH_PACK, BARINADE_PACK] {
        out.insert(p.to_string());
    }
    for p in PEAHAT_PACKS {
        out.insert(p.to_string());
    }
    out.into_iter().collect()
}

pub fn child_clones(t: &ST) -> Vec<(String, Tr)> {
    let mut out: Vec<(String, Tr)> = Vec::new();
    for child in ALL_CHILDREN {
        for tier in t.tiers(child) {
            if tier != Tr::M {
                out.push((child.to_string(), tier));
            }
        }
    }
    out
}

fn actor_for(child: &str, tier: Tr) -> String {
    if tier == Tr::M {
        child.to_string()
    } else {
        sized_actor_name(child, tier)
    }
}

fn key_bytes(a: &mut Ab, s: &str) -> Vec<u8> {
    a.pool.add(s).to_le_bytes().to_vec()
}

fn par(a: &mut Ab, seed: &str, kids: &[usize]) -> Res<usize> {
    let mut s: Sp = Sp::composite(PARALLEL, seed).prop(0, "EndPolicy", vec![0; 4]).prop(0, "ResultPolicy", vec![0; 4]);
    for k in kids {
        s = s.kid(*k, "");
    }
    a.add_node(&s)
}

fn random_create_tree(a: &mut Ab, prefix: &str, hold_key: &str, index: i32, child: &str, t: &ST) -> Res<usize> {
    let tiers: Vec<Tr> = t.tiers(child);
    let mut weighted: Vec<(Tr, u32)> = tiers.into_iter().map(|tr| (tr, t.weights.get(&tr).copied().unwrap_or(1).max(1))).collect();
    if weighted.is_empty() {
        weighted.push((Tr::M, 1));
    }
    build_weighted(a, prefix, hold_key, index, child, &weighted)
}

fn build_weighted(a: &mut Ab, prefix: &str, hold_key: &str, index: i32, child: &str, items: &[(Tr, u32)]) -> Res<usize> {
    let (tier, w): (Tr, u32) = items[0];
    let actor: String = actor_for(child, tier);
    let name_b: Vec<u8> = key_bytes(a, &actor);
    let key_b: Vec<u8> = key_bytes(a, hold_key);
    let leaf: usize = a.add_node(
        &Sp::node(CREATE, &format!("{prefix} create {index} {actor}"))
            .prop(1, "ExecuteEveryFrame", flag(false))
            .constant(0, "Index", index.to_le_bytes().to_vec())
            .constant(3, "ActorFileName", name_b)
            .constant(3, "Key", key_b),
    )?;
    if items.len() == 1 {
        return Ok(leaf);
    }
    let rest: u32 = items[1..].iter().map(|(_, x)| *x).sum();
    let other: usize = build_weighted(a, prefix, hold_key, index, child, &items[1..])?;
    let q: usize = a.add_node(
        &Sp::query(RANDOM, &format!("{prefix} rand {index} {}", tier.key()))
            .constant(2, "FalseProbability", (rest as f32).to_le_bytes().to_vec())
            .constant(2, "TrueProbability", (w as f32).to_le_bytes().to_vec())
            .out(1, "Bool"),
    )?;
    a.add_node(&switch(&format!("{prefix} pick {index} {}", tier.key()), q, leaf, other))
}

fn slot_filler(a: &mut Ab, prefix: &str, hold_key: &str, index: i32, child: &str, t: &ST) -> Res<usize> {
    let key_b: Vec<u8> = key_bytes(a, hold_key);
    let ready: usize = a.add_node(
        &Sp::query(VALID_LINK, &format!("{prefix} valid {index}"))
            .constant(0, "index", index.to_le_bytes().to_vec())
            .constant(3, "key", key_b)
            .out(1, "Bool"),
    )?;
    let idle: usize = a.add_node(&Sp::node(IDLE, &format!("{prefix} idle {index}")))?;
    let make: usize = random_create_tree(a, prefix, hold_key, index, child, t)?;
    a.add_node(&switch(&format!("{prefix} gate {index}"), ready, idle, make))
}

fn multi_slot_filler(a: &mut Ab, prefix: &str, hold_key: &str, max: i32, child: &str, t: &ST) -> Res<usize> {
    let mut slots: Vec<usize> = Vec::new();
    for i in 0..max {
        slots.push(slot_filler(a, prefix, hold_key, i, child, t)?);
    }
    if slots.len() == 1 {
        return Ok(slots[0]);
    }
    if slots.len() <= CHUNK {
        return par(a, &format!("{prefix} all"), &slots);
    }
    let mut groups: Vec<usize> = Vec::new();
    for (g, chunk) in slots.chunks(CHUNK).enumerate() {
        groups.push(par(a, &format!("{prefix} grp {g}"), chunk)?);
    }
    par(a, &format!("{prefix} top"), &groups)
}

fn verify_ainb(a: &Ab, label: &str) -> Res<Vec<u8>> {
    let bad: Vec<String> = ai::audit(a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("enemy sizes {label}: {}", bad.join("; "))));
    }
    let out: Vec<u8> = a.write()?;
    let back: Ab = Ab::parse(&out)?;
    if back.write()? != out {
        return Err(E::Msg(format!("enemy sizes {label}: graph does not round-trip")));
    }
    Ok(out)
}

pub fn patch_utility_graph(raw: &[u8], hold_key: &str, max: i32, child: &str, t: &ST) -> Res<Vec<u8>> {
    let mut a: Ab = Ab::parse(raw)?;
    if !a.find_els(CREATE).is_empty() {
        return Err(E::Msg(format!("enemy sizes: {child} utility graph is already patched")));
    }
    for i in a.find_els(READY_STATE) {
        crate::custom_enemies::floormaster_mini::rename(&mut a, i, VALID_LINK);
    }
    let top: usize = ai::root(&a).ok_or_else(|| E::Msg(format!("enemy sizes: {child} utility graph has no root")))?;
    let filler: usize = multi_slot_filler(&mut a, &format!("ootrr sz {hold_key}"), hold_key, max, child, t)?;
    if a.el_type(top) == PARALLEL {
        let idx: usize = a.params[top].group(2).len();
        let empty: u32 = a.pool.add("");
        a.params[top].add_plug(2, idx, Pg { a: filler as u32, b: empty, extra: Vec::new() })?;
    } else {
        let wrap: usize = par(&mut a, &format!("ootrr sz wrap {hold_key}"), &[top, filler])?;
        ai::set_root(&mut a, wrap)?;
    }
    verify_ainb(&a, child)
}

fn rename_cancel_sleep(a: &mut Ab, i: usize) -> Res<()> {
    crate::custom_enemies::floormaster_mini::rename(a, i, ENABLE_CANCEL_SLEEP);
    if let Some(g) = a.find_in(i, 0, "index") {
        a.set_in_name(0, g, "Index")?;
    }
    if let Some(g) = a.find_in(i, 3, "key") {
        a.set_in_name(3, g, "Key")?;
    }
    for g in a.output_ids(i, 1) {
        if a.out_name(1, g) == Some("Bool") {
            a.set_out_name(1, g, "Result")?;
        }
    }
    Ok(())
}

pub fn patch_egg_graph(raw: &[u8], t: &ST) -> Res<Vec<u8>> {
    let mut a: Ab = Ab::parse(raw)?;
    if !a.find_els(CREATE).is_empty() {
        return Err(E::Format("enemy sizes: Gohma egg graph is already patched"));
    }
    for i in a.find_els(READY_STATE) {
        rename_cancel_sleep(&mut a, i)?;
    }
    let top: usize = ai::root(&a).ok_or(E::Format("enemy sizes: Gohma egg graph has no root"))?;
    let key_b: Vec<u8> = key_bytes(&mut a, "Gohma_Larva");
    let valid: usize = a.add_node(
        &Sp::query(VALID_LINK, "ootrr sz egg valid")
            .constant(0, "index", 0i32.to_le_bytes().to_vec())
            .constant(3, "key", key_b)
            .out(1, "Bool"),
    )?;
    let make: usize = random_create_tree(&mut a, "ootrr sz egg", "Gohma_Larva", 0, GOHMA_LARVA_CHILD, t)?;
    let gate: usize = a.add_node(&switch("ootrr sz egg gate", valid, top, make))?;
    ai::set_root(&mut a, gate)?;
    verify_ainb(&a, "Gohma egg")
}

pub fn patch_gohma_summon(raw: &[u8], t: &ST) -> Res<Vec<u8>> {
    let mut a: Ab = Ab::parse(raw)?;
    if !a.find_els(CREATE).is_empty() {
        return Err(E::Format("enemy sizes: Queen Gohma summon graph is already patched"));
    }
    if a.els.len() <= GOHMA_CREATE_PARENT || a.el_name(GOHMA_CREATE_NODE) != GOHMA_CREATE_CLASS {
        return Err(E::Format("enemy sizes: Queen Gohma egg create node moved, the game files differ"));
    }
    let idx_g: usize = a.find_in(GOHMA_CREATE_NODE, 0, "Index").ok_or(E::Format("enemy sizes: Queen Gohma node 14 has no Index input"))?;
    let idx_inp: ai::Input = a.input(0, idx_g).ok_or(E::Format("enemy sizes: Queen Gohma node 14 Index out of range"))?;
    let tree: usize = random_create_tree(&mut a, "ootrr sz gohma egg", GOHMA_BOSS_KEY, 0, GOHMA_BOSS_CHILD, t)?;
    for leaf in a.find_els(CREATE) {
        let g: usize = a.find_in(leaf, 0, "Index").ok_or(E::Format("enemy sizes: create leaf missing Index"))?;
        a.set_in_flags(0, g, idx_inp.flags)?;
        a.set_in_val(0, g, &idx_inp.val)?;
    }
    let p: &mut ai::Param = a.params.get_mut(GOHMA_CREATE_PARENT).ok_or(E::Format("enemy sizes: Queen Gohma summon selector missing"))?;
    let s: usize = p.pl[0][0] as usize + p.pl[1][0] as usize;
    let e: usize = s + p.pl[2][0] as usize;
    let hits: Vec<usize> = (s..e).filter(|&j| p.plugs[j].a as usize == GOHMA_CREATE_NODE).collect();
    if hits.len() != 1 {
        return Err(E::Format("enemy sizes: Queen Gohma egg create plug changed, the game files differ"));
    }
    p.plugs[hits[0]].a = tree as u32;
    verify_ainb(&a, "Queen Gohma summon")
}

pub fn wild_holder_entry(max: i32, keep_sleep_delete: bool) -> Nd {
    let mut fields: Vec<(String, Nd)> = vec![
        ("DependencyWithHolder".to_string(), Nd::U32(DEPENDENCY)),
        ("IsAutoRecreate".to_string(), Nd::Bool(false)),
        ("IsCreateFirstWithHolder".to_string(), Nd::Bool(false)),
        ("IsEnableModelAlphaFadeIn".to_string(), Nd::Bool(false)),
        ("IsEnableSleepDeleteWithHolder".to_string(), Nd::Bool(keep_sleep_delete)),
        ("IsEnableWaitCreateAndIgnition".to_string(), Nd::Bool(false)),
        ("IsWildActor".to_string(), Nd::Bool(true)),
    ];
    if max > 1 {
        fields.push(("MaxActors".to_string(), Nd::I32(max)));
    }
    Nd::Map(fields)
}

pub fn patch_holder_wild(raw: &[u8], key: &str, max: i32) -> Res<Vec<u8>> {
    let mut y: By = By::parse(raw)?;
    let held: &mut Nd = y.root.get_mut(HELD).ok_or_else(|| E::Msg(format!("enemy sizes: holder for {key} has no {HELD}")))?;
    let sleep_del: bool = match held.get(key).and_then(|e| e.get("IsEnableSleepDeleteWithHolder")) {
        Some(Nd::Bool(b)) => *b,
        _ => false,
    };
    held.set(key, wild_holder_entry(max, sleep_del));
    y.write()
}

pub fn patch_barinade_holder(raw: &[u8], seed: &str, t: &ST) -> Res<Vec<u8>> {
    let mut y: By = By::parse(raw)?;
    let held: &mut Nd = y.root.get_mut(HELD).ok_or(E::Format("enemy sizes: Barinade holder has no ActorHoldSettings"))?;
    for key in BARINADE_KEYS {
        let tier: Tr = sp::roll_tier(&BARINADE_TIERS, &t.weights, &format!("enemy-size-spawn|{seed}|barinade|{key}"));
        let actor: String = actor_for(BARINADE_CHILD, tier);
        let entry: &mut Nd = held.get_mut(key).ok_or_else(|| E::Msg(format!("enemy sizes: Barinade holder missing {key}")))?;
        entry.set("Actor", Nd::Str(work(&pk::actor_file(&actor))));
    }
    y.write()
}

fn replace_entry(es: &mut Vec<En>, name: &str, data: Vec<u8>) {
    if let Some(e) = es.iter_mut().find(|e| e.name == name) {
        e.data = data;
    } else {
        es.push(En { name: name.to_string(), data });
    }
}

fn patch_holder_pack(raw: &[u8], s: HolderSpawn, t: &ST) -> Res<(Vec<u8>, Vec<(String, usize, String, usize)>)> {
    let mut es: Vec<En> = sa::parse(raw)?;
    let h_raw: Vec<u8> = sa::get(&es, s.holder).ok_or_else(|| E::Msg(format!("enemy sizes: {} has no {}", s.pack, s.holder)))?.data.clone();
    let g_raw: Vec<u8> = sa::get(&es, s.graph).ok_or_else(|| E::Msg(format!("enemy sizes: {} has no {}", s.pack, s.graph)))?.data.clone();
    let h_new: Vec<u8> = patch_holder_wild(&h_raw, s.key, s.max)?;
    let g_new: Vec<u8> = patch_utility_graph(&g_raw, s.key, s.max, s.child, t)?;
    let grown: Vec<(String, usize, String, usize)> = vec![
        (s.holder.to_string(), h_new.len(), s.holder.to_string(), h_raw.len()),
        (s.graph.to_string(), g_new.len(), s.graph.to_string(), g_raw.len()),
    ];
    replace_entry(&mut es, s.holder, h_new);
    replace_entry(&mut es, s.graph, g_new);
    Ok((sa::write(&es)?, grown))
}

fn patch_egg_pack(raw: &[u8], t: &ST) -> Res<(Vec<u8>, Vec<(String, usize, String, usize)>)> {
    let mut es: Vec<En> = sa::parse(raw)?;
    let h_raw: Vec<u8> = sa::get(&es, EGG_HOLDER).ok_or(E::Format("enemy sizes: egg pack has no holder"))?.data.clone();
    let g_raw: Vec<u8> = sa::get(&es, EGG_AI).ok_or(E::Format("enemy sizes: egg pack has no AI root"))?.data.clone();
    let h_new: Vec<u8> = patch_holder_wild(&h_raw, "Gohma_Larva", 1)?;
    let g_new: Vec<u8> = patch_egg_graph(&g_raw, t)?;
    let mut grown: Vec<(String, usize, String, usize)> = vec![
        (EGG_HOLDER.to_string(), h_new.len(), EGG_HOLDER.to_string(), h_raw.len()),
        (EGG_AI.to_string(), g_new.len(), EGG_AI.to_string(), g_raw.len()),
    ];
    replace_entry(&mut es, EGG_HOLDER, h_new);
    replace_entry(&mut es, EGG_AI, g_new);
    if let Some(priv_raw) = sa::get(&es, mn::EGG_AI).map(|e| e.data.clone()) {
        let mut pa: Ab = Ab::parse(&priv_raw)?;
        let hits: Vec<usize> = pa.find_els(READY_STATE);
        if !hits.is_empty() {
            for i in hits {
                rename_cancel_sleep(&mut pa, i)?;
            }
            let p_new: Vec<u8> = verify_ainb(&pa, "boss egg larvaless")?;
            grown.push((mn::EGG_AI.to_string(), p_new.len(), mn::EGG_AI.to_string(), priv_raw.len()));
            replace_entry(&mut es, mn::EGG_AI, p_new);
        }
    }
    Ok((sa::write(&es)?, grown))
}

fn patch_gohma_boss_pack(raw: &[u8], t: &ST) -> Res<(Vec<u8>, Vec<(String, usize, String, usize)>)> {
    let mut es: Vec<En> = sa::parse(raw)?;
    let h_raw: Vec<u8> = sa::get(&es, GOHMA_BOSS_HOLDER).ok_or(E::Format("enemy sizes: Queen Gohma has no holder"))?.data.clone();
    let g_raw: Vec<u8> = sa::get(&es, GOHMA_SUMMON).ok_or(E::Format("enemy sizes: Queen Gohma has no summon graph"))?.data.clone();
    let h_new: Vec<u8> = patch_holder_wild(&h_raw, GOHMA_BOSS_KEY, 3)?;
    let g_new: Vec<u8> = patch_gohma_summon(&g_raw, t)?;
    let grown: Vec<(String, usize, String, usize)> = vec![
        (GOHMA_BOSS_HOLDER.to_string(), h_new.len(), GOHMA_BOSS_HOLDER.to_string(), h_raw.len()),
        (GOHMA_SUMMON.to_string(), g_new.len(), GOHMA_SUMMON.to_string(), g_raw.len()),
    ];
    replace_entry(&mut es, GOHMA_BOSS_HOLDER, h_new);
    replace_entry(&mut es, GOHMA_SUMMON, g_new);
    Ok((sa::write(&es)?, grown))
}

fn patch_floormaster_truth_pack(raw: &[u8], t: &ST) -> Res<(Vec<u8>, Vec<(String, usize, String, usize)>)> {
    let mut es: Vec<En> = sa::parse(raw)?;
    let h_raw: Vec<u8> = sa::get(&es, FLOOR_TRUTH_HOLDER).ok_or(E::Format("enemy sizes: Floormaster Truth has no holder"))?.data.clone();
    let u_raw: Vec<u8> = sa::get(&es, FLOOR_UTIL_SRC).ok_or(E::Format("enemy sizes: Floormaster Truth has no utility graph"))?.data.clone();
    let b_raw: Vec<u8> = sa::get(&es, FLOOR_BSA_SRC).ok_or(E::Format("enemy sizes: Floormaster Truth has no BSAParam"))?.data.clone();
    let a_raw: Vec<u8> = sa::get(&es, FLOOR_TRUTH_ACTOR).ok_or(E::Format("enemy sizes: Floormaster Truth has no ActorParam"))?.data.clone();
    let shared_h_path: &str = UTILITY_SPAWNS[1].holder;
    let shared_h_raw: Option<Vec<u8>> = sa::get(&es, shared_h_path).map(|e| e.data.clone());

    let h_new: Vec<u8> = patch_holder_wild(&h_raw, "Little", 3)?;
    let shared_u_new: Vec<u8> = patch_utility_graph(&u_raw, "Little", 3, UTILITY_SPAWNS[1].child, t)?;
    let mut u_graph: Ab = Ab::parse(&patch_utility_graph(&u_raw, "Little", 3, FLOOR_TRUTH_CHILD, t)?)?;
    ai::retitle(&mut u_graph, FLOOR_TRUTH_UTIL_TITLE);
    let u_new: Vec<u8> = verify_ainb(&u_graph, "Floormaster Truth utility")?;

    let mut b_byml: By = By::parse(&b_raw)?;
    b_byml.root.set(UTIL_KEY, Nd::Str(FLOOR_TRUTH_UTIL_WORK.to_string()));
    let b_new: Vec<u8> = b_byml.write()?;

    let mut a_byml: By = By::parse(&a_raw)?;
    if !matches!(a_byml.root.get("Components"), Some(Nd::Map(_))) {
        a_byml.root.set("Components", Nd::Map(Vec::new()));
    }
    let comps: &mut Nd = a_byml.root.get_mut("Components").ok_or(E::Format("enemy sizes: Floormaster Truth Components not a map"))?;
    comps.set(BSA_REF, Nd::Str(format!("?{FLOOR_TRUTH_BSA}")));
    let a_new: Vec<u8> = a_byml.write()?;

    let mut grown: Vec<(String, usize, String, usize)> = vec![
        (FLOOR_TRUTH_HOLDER.to_string(), h_new.len(), FLOOR_TRUTH_HOLDER.to_string(), h_raw.len()),
        (FLOOR_UTIL_SRC.to_string(), shared_u_new.len(), FLOOR_UTIL_SRC.to_string(), u_raw.len()),
        (FLOOR_TRUTH_UTIL.to_string(), u_new.len(), FLOOR_UTIL_SRC.to_string(), u_raw.len()),
        (FLOOR_TRUTH_BSA.to_string(), b_new.len(), FLOOR_BSA_SRC.to_string(), b_raw.len()),
        (FLOOR_TRUTH_ACTOR.to_string(), a_new.len(), FLOOR_TRUTH_ACTOR.to_string(), a_raw.len()),
    ];
    replace_entry(&mut es, FLOOR_TRUTH_HOLDER, h_new);
    replace_entry(&mut es, FLOOR_UTIL_SRC, shared_u_new);
    replace_entry(&mut es, FLOOR_TRUTH_UTIL, u_new);
    replace_entry(&mut es, FLOOR_TRUTH_BSA, b_new);
    replace_entry(&mut es, FLOOR_TRUTH_ACTOR, a_new);
    if let Some(sh_raw) = shared_h_raw {
        let sh_new: Vec<u8> = patch_holder_wild(&sh_raw, "Little", 3)?;
        grown.push((shared_h_path.to_string(), sh_new.len(), shared_h_path.to_string(), sh_raw.len()));
        replace_entry(&mut es, shared_h_path, sh_new);
    }
    Ok((sa::write(&es)?, grown))
}

fn patch_barinade_pack(raw: &[u8], seed: &str, t: &ST) -> Res<(Vec<u8>, Vec<(String, usize, String, usize)>)> {
    let mut es: Vec<En> = sa::parse(raw)?;
    let h_raw: Vec<u8> = sa::get(&es, BARINADE_HOLDER).ok_or(E::Format("enemy sizes: Barinade has no holder"))?.data.clone();
    let h_new: Vec<u8> = patch_barinade_holder(&h_raw, seed, t)?;
    let grown: Vec<(String, usize, String, usize)> = vec![(BARINADE_HOLDER.to_string(), h_new.len(), BARINADE_HOLDER.to_string(), h_raw.len())];
    replace_entry(&mut es, BARINADE_HOLDER, h_new);
    Ok((sa::write(&es)?, grown))
}

fn build_weighted_bb_str(a: &mut Ab, prefix: &str, items: &[(Tr, u32)]) -> Res<usize> {
    let (tier, w): (Tr, u32) = items[0];
    let actor: String = actor_for(PEAHAT_CHILD, tier);
    let path: String = work(&pk::actor_file(&actor));
    let val_b: Vec<u8> = key_bytes(a, &path);
    let key_b: Vec<u8> = key_bytes(a, PEAHAT_BB_KEY);
    let leaf: usize = a.add_node(
        &Sp::node(SET_STR, &format!("{prefix} set {actor}"))
            .prop(0, "BlackboardType", 1i32.to_le_bytes().to_vec())
            .prop(1, "ExecuteOnce", flag(false))
            .prop(1, "IsIgnoreNotExistsError", flag(false))
            .prop(3, "BlackboardKey", key_b)
            .constant(3, "String", val_b),
    )?;
    if items.len() == 1 {
        return Ok(leaf);
    }
    let rest: u32 = items[1..].iter().map(|(_, x)| *x).sum();
    let other: usize = build_weighted_bb_str(a, prefix, &items[1..])?;
    let q: usize = a.add_node(
        &Sp::query(RANDOM, &format!("{prefix} rand {}", tier.key()))
            .constant(2, "FalseProbability", (rest as f32).to_le_bytes().to_vec())
            .constant(2, "TrueProbability", (w as f32).to_le_bytes().to_vec())
            .out(1, "Bool"),
    )?;
    a.add_node(&switch(&format!("{prefix} pick {}", tier.key()), q, leaf, other))
}

pub fn patch_peahat_shooter(raw: &[u8], t: &ST) -> Res<Vec<u8>> {
    let mut y: By = By::parse(raw)?;
    let arr: &mut Vec<Nd> = y.root.get_mut("ShootableActorSettings").and_then(Nd::as_arr_mut).ok_or(E::Format("enemy sizes: Peahat ShooterParam has no ShootableActorSettings"))?;
    let base: Nd = arr.first().ok_or(E::Format("enemy sizes: Peahat ShooterParam is empty"))?.clone();
    let mut out: Vec<Nd> = Vec::new();
    for tier in t.tiers(PEAHAT_CHILD) {
        let actor: String = actor_for(PEAHAT_CHILD, tier);
        let mut row: Nd = base.clone();
        row.set("Actor", Nd::Str(work(&pk::actor_file(&actor))));
        row.set("KeyHash", Nd::U32(murmur3_32(actor.as_bytes(), 0)));
        row.set("MaxActors", Nd::I32(if tier == Tr::M { 3 } else { 2 }));
        out.push(row);
    }
    *arr = out;
    y.write()
}

pub fn patch_peahat_bb(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: By = By::parse(raw)?;
    let row: Nd = Nd::Map(vec![
        ("BBKey".to_string(), Nd::Str(PEAHAT_BB_KEY.to_string())),
        ("InitVal".to_string(), Nd::Str(work(&pk::actor_file(PEAHAT_CHILD)))),
        ("IsInstanceParam".to_string(), Nd::Bool(false)),
        ("IsRecord".to_string(), Nd::Bool(false)),
        ("IsSafeParamForExternalTools".to_string(), Nd::Bool(false)),
    ]);
    if y.root.get("BlackboardParamStringArray").is_none() {
        y.root.set("BlackboardParamStringArray", Nd::Arr(Vec::new()));
    }
    let arr: &mut Vec<Nd> = y.root.get_mut("BlackboardParamStringArray").and_then(Nd::as_arr_mut).ok_or(E::Format("enemy sizes: Peahat BB StringArray not an array"))?;
    if !arr.iter().any(|r| r.get("BBKey").and_then(Nd::as_str) == Some(PEAHAT_BB_KEY)) {
        arr.push(row);
    }
    y.write()
}

pub fn patch_peahat_module(raw: &[u8], seq: usize, prep: usize, shoot: usize, t: &ST) -> Res<Vec<u8>> {
    let mut a: Ab = Ab::parse(raw)?;
    if !a.find_els(SET_STR).is_empty() {
        return Err(E::Format("enemy sizes: Peahat module is already patched"));
    }
    if a.els.len() <= shoot || a.el_name(prep) != SHOOT_PREPARE || a.el_name(shoot) != SHOOT_FIRE {
        return Err(E::Format("enemy sizes: Peahat shooter nodes moved, the game files differ"));
    }
    let tiers: Vec<Tr> = t.tiers(PEAHAT_CHILD);
    let weighted: Vec<(Tr, u32)> = tiers.into_iter().map(|tr| (tr, t.weights.get(&tr).copied().unwrap_or(1).max(1))).collect();
    let roll: usize = build_weighted_bb_str(&mut a, &format!("ootrr sz peahat {seq}"), &weighted)?;
    let empty: u32 = a.pool.add("");
    a.params[seq].add_plug(2, 0, Pg { a: roll as u32, b: empty, extra: Vec::new() })?;
    let key_b: Vec<u8> = key_bytes(&mut a, PEAHAT_BB_KEY);
    let get: usize = a.add_node(
        &Sp::query(GET_STR, &format!("ootrr sz peahat get {seq}"))
            .prop(0, "BlackboardType", 1i32.to_le_bytes().to_vec())
            .prop(3, "BlackboardKey", key_b)
            .out(3, "String"),
    )?;
    a.link_str(prep, "ActorName", get as i16, 0)?;
    a.link_str(shoot, "ActorName", get as i16, 0)?;
    verify_ainb(&a, "Peahat shooter")
}

fn patch_peahat_pack(raw: &[u8], t: &ST) -> Res<(Vec<u8>, Vec<(String, usize, String, usize)>)> {
    let mut es: Vec<En> = sa::parse(raw)?;
    let mut grown: Vec<(String, usize, String, usize)> = Vec::new();
    let s_raw: Vec<u8> = sa::get(&es, PEAHAT_SHOOTER).ok_or(E::Format("enemy sizes: Peahat has no ShooterParam"))?.data.clone();
    let s_new: Vec<u8> = patch_peahat_shooter(&s_raw, t)?;
    grown.push((PEAHAT_SHOOTER.to_string(), s_new.len(), PEAHAT_SHOOTER.to_string(), s_raw.len()));
    replace_entry(&mut es, PEAHAT_SHOOTER, s_new);

    let b_raw: Vec<u8> = sa::get(&es, PEAHAT_BB).ok_or(E::Format("enemy sizes: Peahat has no BlackboardParamTable"))?.data.clone();
    let b_new: Vec<u8> = patch_peahat_bb(&b_raw)?;
    grown.push((PEAHAT_BB.to_string(), b_new.len(), PEAHAT_BB.to_string(), b_raw.len()));
    replace_entry(&mut es, PEAHAT_BB, b_new);

    for (path, seq, prep, shoot) in PEAHAT_MODULES {
        let m_raw: Vec<u8> = sa::get(&es, path).ok_or_else(|| E::Msg(format!("enemy sizes: Peahat has no {path}")))?.data.clone();
        let m_new: Vec<u8> = patch_peahat_module(&m_raw, seq, prep, shoot, t)?;
        grown.push((path.to_string(), m_new.len(), path.to_string(), m_raw.len()));
        replace_entry(&mut es, path, m_new);
    }
    Ok((sa::write(&es)?, grown))
}

fn read_pack(rf: &mut Rf, have: &dyn Fn(&str) -> Option<Vec<u8>>, path: &str) -> Res<(Vec<u8>, u32)> {
    let z: Vec<u8> = match have(path) {
        Some(v) => v,
        None => rf.read(path)?,
    };
    let id: u32 = dict_id(&z).unwrap_or(PACK_DICT);
    let raw: Vec<u8> = rf.zs.decompress(&z)?;
    Ok((raw, id))
}

fn raise(rst: &mut Rst, name: &str, want: u32) -> Res<()> {
    if want > rst.get(name).unwrap_or(0) {
        rst.set_size(name, want)?;
    }
    Ok(())
}

fn emit_pack(pack: &MP, rst: &mut Rst, path: &str, raw: Vec<u8>, id: u32, inner: &[(String, usize, String, usize)]) -> Res<()> {
    for (name, len, peer, peer_len) in inner {
        let want: u32 = file_size(rst, &[(peer.clone(), *peer_len)], name, *len)?;
        raise(rst, name, want)?;
    }
    raise(rst, path, pack_size(raw.len())?)?;
    let z: Vec<u8> = zs::compress_raw(&raw, Some(id))?;
    let out: Ot = Ot { path: path.to_string(), old: 0, new: raw.len(), z };
    pack.write_romfs(&out.path, &out.z)?;
    Ok(())
}

pub fn write(rf: &mut Rf, pack: &MP, rst: &mut Option<Rst>, seed: &str, t: &ST) -> Res<usize> {
    let root: PB = pack.work.join("romfs");
    if rst.is_none() {
        *rst = Some(rsizetable::load(rf)?);
    }
    let tb: &mut Rst = rst.as_mut().ok_or(E::Format("enemy sizes: no size table"))?;
    let mut jobs: Vec<(String, Vec<u8>, u32, Vec<(String, usize, String, usize)>)> = Vec::new();
    crate::staging::with_staged(&root, |have| -> Res<()> {
        for s in UTILITY_SPAWNS {
            let (raw, id): (Vec<u8>, u32) = read_pack(rf, have, s.pack)?;
            let (new_raw, inner): (Vec<u8>, Vec<(String, usize, String, usize)>) = patch_holder_pack(&raw, s, t)?;
            jobs.push((s.pack.to_string(), new_raw, id, inner));
        }
        for ep in [EGG_PACK, BOSS_EGG_PACK] {
            let (raw, id): (Vec<u8>, u32) = read_pack(rf, have, ep)?;
            let (new_raw, inner): (Vec<u8>, Vec<(String, usize, String, usize)>) = patch_egg_pack(&raw, t)?;
            jobs.push((ep.to_string(), new_raw, id, inner));
        }
        {
            let (raw, id): (Vec<u8>, u32) = read_pack(rf, have, GOHMA_BOSS_PACK)?;
            let (new_raw, inner): (Vec<u8>, Vec<(String, usize, String, usize)>) = patch_gohma_boss_pack(&raw, t)?;
            jobs.push((GOHMA_BOSS_PACK.to_string(), new_raw, id, inner));
        }
        {
            let (raw, id): (Vec<u8>, u32) = read_pack(rf, have, FLOOR_TRUTH_PACK)?;
            let (new_raw, inner): (Vec<u8>, Vec<(String, usize, String, usize)>) = patch_floormaster_truth_pack(&raw, t)?;
            jobs.push((FLOOR_TRUTH_PACK.to_string(), new_raw, id, inner));
        }
        {
            let (raw, id): (Vec<u8>, u32) = read_pack(rf, have, BARINADE_PACK)?;
            let (new_raw, inner): (Vec<u8>, Vec<(String, usize, String, usize)>) = patch_barinade_pack(&raw, seed, t)?;
            jobs.push((BARINADE_PACK.to_string(), new_raw, id, inner));
        }
        for pp in PEAHAT_PACKS {
            let (raw, id): (Vec<u8>, u32) = read_pack(rf, have, pp)?;
            let (new_raw, inner): (Vec<u8>, Vec<(String, usize, String, usize)>) = patch_peahat_pack(&raw, t)?;
            jobs.push((pp.to_string(), new_raw, id, inner));
        }
        Ok(())
    })?;
    let mut actor_info_out: Option<(Vec<u8>, u32)> = None;
    crate::staging::with_staged(&root, |have| -> Res<()> {
        let (iraw, iid): (Vec<u8>, u32) = pk::current(rf, have, ACTOR_INFO)?;
        let small: Set<String> = [
            "Enemy_Bari",
            "Enemy_Floormaster",
            "Enemy_Floormaster_Truth",
            "Enemy_Gohma_Egg",
            "Enemy_DungeonBoss_Gohma_Egg",
            "Enemy_DungeonBoss_Gohma",
            "Enemy_Peahat",
            "Enemy_Peahat_AircraftCarrier",
        ]
        .into_iter()
        .map(str::to_string)
        .collect();
        let big: Set<String> = ["Enemy_DungeonBoss_Dodongo", "Enemy_MiddleBoss_BigOcto"].into_iter().map(str::to_string).collect();
        let step1: Vec<u8> = hook::grow_heap(&iraw, &small, 0x10000, "enemy sizes spawners")?;
        let step2: Vec<u8> = hook::grow_heap(&step1, &big, 0x40000, "enemy sizes big spawners")?;
        actor_info_out = Some((step2, iid));
        Ok(())
    })?;
    let mut count: usize = jobs.len();
    for (path, raw, id, inner) in jobs {
        emit_pack(pack, tb, &path, raw, id, &inner)?;
    }
    if let Some((raw, id)) = actor_info_out {
        let z: Vec<u8> = zs::compress_raw(&raw, Some(id))?;
        pack.write_romfs(ACTOR_INFO, &z)?;
        count += 1;
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::difficulty::size_data::table;

    fn dump() -> Option<PB> {
        let p: PB = PB::from(std::env::var_os("OOTRR_ROMFS")?);
        p.exists().then_some(p)
    }

    #[test]
    fn child_clones_cover_all_nine_spawner_children_for_all_four_sized_tiers() {
        let t: &ST = table().unwrap();
        let clones: Vec<(String, Tr)> = child_clones(t);
        assert_eq!(clones.len(), ALL_CHILDREN.len() * 4);
        assert!(clones.iter().all(|(_, tr)| *tr != Tr::M));
    }

    #[test]
    fn barinade_holder_picks_two_deterministic_sizes_in_s_m_l() {
        let t: &ST = table().unwrap();
        let raw: Vec<u8> = By {
            root: Nd::Map(vec![(
                HELD.to_string(),
                Nd::Map(vec![
                    ("JellyfishFirst".to_string(), Nd::Map(vec![("Actor".to_string(), Nd::Str("Work/Actor/Enemy_DungeonBoss_Barinade_Jellyfish.engine__actor__ActorParam.gyml".to_string()))])),
                    ("JellyfishSecond".to_string(), Nd::Map(vec![("Actor".to_string(), Nd::Str("Work/Actor/Enemy_DungeonBoss_Barinade_Jellyfish.engine__actor__ActorParam.gyml".to_string()))])),
                ]),
            )]),
            version: 7,
            big: false,
        }
        .write()
        .unwrap();
        let out: Vec<u8> = patch_barinade_holder(&raw, "seed-42", t).unwrap();
        let y: By = By::parse(&out).unwrap();
        let allowed: Vec<String> = BARINADE_TIERS.iter().map(|tr| work(&pk::actor_file(&actor_for(BARINADE_CHILD, *tr)))).collect();
        for key in BARINADE_KEYS {
            let got: &str = y.root.get(HELD).unwrap().get(key).unwrap().get("Actor").unwrap().as_str().unwrap();
            assert!(allowed.iter().any(|a| a == got), "{key}: {got}");
        }
        assert_eq!(out, patch_barinade_holder(&raw, "seed-42", t).unwrap());
    }

    #[test]
    fn real_romfs_spawner_packs_patch_audit_and_keep_shared_egg_parity() {
        let Some(dir) = dump() else {
            return;
        };
        let t: &ST = table().unwrap();
        let mut rf: Rf = Rf::open(&dir).unwrap();
        for s in UTILITY_SPAWNS {
            let z: Vec<u8> = rf.read(s.pack).unwrap();
            let raw: Vec<u8> = rf.zs.decompress(&z).unwrap();
            let (out, inner): (Vec<u8>, Vec<(String, usize, String, usize)>) = patch_holder_pack(&raw, s, t).unwrap();
            assert_eq!(inner.len(), 2);
            let es: Vec<En> = sa::parse(&out).unwrap();
            let g: Ab = Ab::parse(&sa::get(&es, s.graph).unwrap().data).unwrap();
            assert!(ai::audit(&g).is_empty());
            assert_eq!(g.find_els(CREATE).len(), s.max as usize * 5);
        }
        let egg_raw: Vec<u8> = rf.zs.decompress(&rf.read(EGG_PACK).unwrap()).unwrap();
        let boss_egg_raw: Vec<u8> = rf.zs.decompress(&rf.read(BOSS_EGG_PACK).unwrap()).unwrap();
        let (egg_out, _): (Vec<u8>, _) = patch_egg_pack(&egg_raw, t).unwrap();
        let (boss_egg_out, _): (Vec<u8>, _) = patch_egg_pack(&boss_egg_raw, t).unwrap();
        let egg_es: Vec<En> = sa::parse(&egg_out).unwrap();
        let boss_egg_es: Vec<En> = sa::parse(&boss_egg_out).unwrap();
        assert_eq!(sa::get(&egg_es, EGG_AI).unwrap().data, sa::get(&boss_egg_es, EGG_AI).unwrap().data);
        assert_eq!(sa::get(&egg_es, EGG_HOLDER).unwrap().data, sa::get(&boss_egg_es, EGG_HOLDER).unwrap().data);
        let egg_g: Ab = Ab::parse(&sa::get(&egg_es, EGG_AI).unwrap().data).unwrap();
        assert!(ai::audit(&egg_g).is_empty());
        assert!(egg_g.find_els(READY_STATE).is_empty());
        assert_eq!(egg_g.el_name(134), ENABLE_CANCEL_SLEEP);
        assert!(egg_g.find_in(134, 0, "Index").is_some());
        assert!(egg_g.find_in(134, 3, "Key").is_some());
        assert_eq!(egg_g.output_ids(134, 1).iter().filter_map(|&g| egg_g.out_name(1, g)).collect::<Vec<_>>(), vec!["Result"]);
        assert_ne!(egg_g.out_word(134, 1, 0).unwrap() & ai::build::LINKED, 0);
        assert_eq!(egg_g.find_els(VALID_LINK).len(), 1);
        assert!(egg_g.params[130].group(2).iter().any(|p| p.a as usize == 133));

        let larvaless_raw: Vec<u8> = mn::no_larvae(&boss_egg_raw).unwrap();
        let (larvaless_out, _): (Vec<u8>, _) = patch_egg_pack(&larvaless_raw, t).unwrap();
        let larvaless_es: Vec<En> = sa::parse(&larvaless_out).unwrap();
        assert_eq!(sa::get(&egg_es, EGG_AI).unwrap().data, sa::get(&larvaless_es, EGG_AI).unwrap().data);
        assert_eq!(sa::get(&egg_es, EGG_HOLDER).unwrap().data, sa::get(&larvaless_es, EGG_HOLDER).unwrap().data);
        let priv_g: Ab = Ab::parse(&sa::get(&larvaless_es, mn::EGG_AI).unwrap().data).unwrap();
        assert!(priv_g.find_els(READY_STATE).is_empty());
        assert_eq!(priv_g.el_name(134), ENABLE_CANCEL_SLEEP);
        assert!(priv_g.find_in(134, 0, "Index").is_some());
        assert!(priv_g.find_in(134, 3, "Key").is_some());
        assert_eq!(priv_g.output_ids(134, 1).iter().filter_map(|&g| priv_g.out_name(1, g)).collect::<Vec<_>>(), vec!["Result"]);
        assert_ne!(priv_g.out_word(134, 1, 0).unwrap() & ai::build::LINKED, 0);

        let gohma_raw: Vec<u8> = rf.zs.decompress(&rf.read(GOHMA_BOSS_PACK).unwrap()).unwrap();
        let (gohma_out, _): (Vec<u8>, _) = patch_gohma_boss_pack(&gohma_raw, t).unwrap();
        let gohma_g: Ab = Ab::parse(&sa::get(&sa::parse(&gohma_out).unwrap(), GOHMA_SUMMON).unwrap().data).unwrap();
        assert!(ai::audit(&gohma_g).is_empty());
        let orig_idx: ai::Input = gohma_g.input(0, gohma_g.find_in(GOHMA_CREATE_NODE, 0, "Index").unwrap()).unwrap();
        for leaf in gohma_g.find_els(CREATE) {
            let got: ai::Input = gohma_g.input(0, gohma_g.find_in(leaf, 0, "Index").unwrap()).unwrap();
            assert_eq!(got.flags, orig_idx.flags);
        }

        let fm_raw: Vec<u8> = rf.zs.decompress(&rf.read(UTILITY_SPAWNS[1].pack).unwrap()).unwrap();
        let (fm_out, _): (Vec<u8>, _) = patch_holder_pack(&fm_raw, UTILITY_SPAWNS[1], t).unwrap();
        let fm_es: Vec<En> = sa::parse(&fm_out).unwrap();
        let truth_raw: Vec<u8> = rf.zs.decompress(&rf.read(FLOOR_TRUTH_PACK).unwrap()).unwrap();
        let (truth_out, _): (Vec<u8>, _) = patch_floormaster_truth_pack(&truth_raw, t).unwrap();
        let truth_es: Vec<En> = sa::parse(&truth_out).unwrap();
        assert!(sa::get(&truth_es, FLOOR_TRUTH_UTIL).is_some());
        assert!(sa::get(&truth_es, FLOOR_TRUTH_BSA).is_some());
        assert_eq!(sa::get(&fm_es, FLOOR_UTIL_SRC).unwrap().data, sa::get(&truth_es, FLOOR_UTIL_SRC).unwrap().data);
        assert_eq!(sa::get(&fm_es, UTILITY_SPAWNS[1].holder).unwrap().data, sa::get(&truth_es, UTILITY_SPAWNS[1].holder).unwrap().data);

        let bari_raw: Vec<u8> = rf.zs.decompress(&rf.read(BARINADE_PACK).unwrap()).unwrap();
        let (bari_out, _): (Vec<u8>, _) = patch_barinade_pack(&bari_raw, "test-seed", t).unwrap();
        assert!(sa::get(&sa::parse(&bari_out).unwrap(), BARINADE_HOLDER).is_some());

        let p0_raw: Vec<u8> = rf.zs.decompress(&rf.read(PEAHAT_PACKS[0]).unwrap()).unwrap();
        let p1_raw: Vec<u8> = rf.zs.decompress(&rf.read(PEAHAT_PACKS[1]).unwrap()).unwrap();
        let (p0_out, _): (Vec<u8>, _) = patch_peahat_pack(&p0_raw, t).unwrap();
        let (p1_out, _): (Vec<u8>, _) = patch_peahat_pack(&p1_raw, t).unwrap();
        let p0_es: Vec<En> = sa::parse(&p0_out).unwrap();
        let p1_es: Vec<En> = sa::parse(&p1_out).unwrap();
        assert_eq!(sa::get(&p0_es, PEAHAT_SHOOTER).unwrap().data, sa::get(&p1_es, PEAHAT_SHOOTER).unwrap().data);
        assert_eq!(sa::get(&p0_es, PEAHAT_BB).unwrap().data, sa::get(&p1_es, PEAHAT_BB).unwrap().data);
        for (path, _, _, _) in PEAHAT_MODULES {
            assert_eq!(sa::get(&p0_es, path).unwrap().data, sa::get(&p1_es, path).unwrap().data);
        }
    }
}
