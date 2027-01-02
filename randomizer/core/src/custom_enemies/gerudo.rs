use crate::byml::{Byml, Node};
pub use crate::custom_enemies::pack::{actor_file, pack_of, table_file};
use crate::custom_enemies::pack::{self, Made};
use crate::difficulty::respawn;
use crate::error::{Error as E, Res};
use crate::fight::apply as fa;
use crate::fight::recipe::{parse, Layers, Recipe};
use crate::modpack::Pack;
use crate::pickup_pack::sizes::FILE_MARGIN;
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst};
use crate::sarc::{self, Entry};
use crate::staging::Out;

pub const BASE: &str = "Enemy_MiddleBoss_GerudoThief";
pub const CLASS: &str = "Enemy_C_Gerudo";
pub const FAMILY: &str = "GerudoThief";
pub const EVENTS: &str = "EventStartParameters";
pub const EVENT_NAME: &str = "EventName";
pub const DREAM_NAME: &str = "EventNameInDreamWorld";
pub const KEYS: [&str; 2] = ["Arrest", "Death"];
pub const SHOW: &str = "?Component/BattlePresentationParam/EnemyCommon.game__component__BattlePresentationParam.bgyml";
pub const DEATH_KEY: &str = "DeathRef";
pub const DROP_KEY: &str = "DropRef";
pub const PERC_KEY: &str = "PerceptionReceiverRef";
pub const PERC_BASE: &str = "Component/PerceptionReceiverParam/EnemyBaseOnlySystemOnlyPlayer.game__component__PerceptionReceiverParam.bgyml";
pub const PERC_CLONE: &str = "Component/PerceptionReceiverParam/Enemy_C_Gerudo.game__component__PerceptionReceiverParam.bgyml";
pub const PERC_RANGE: f32 = 30.0;
pub const PERC_ANGLE: f32 = 180.0;
pub const COMMON_KEY: &str = "EnemyCommonParam";
pub const COMMON_BASE: &str = "GameParameter/EnemyCommonParam/Enemy_MiddleBoss_GerudoThief.game__enemy__EnemyCommonParam.bgyml";
pub const COMMON_CLONE: &str = "GameParameter/EnemyCommonParam/Enemy_C_Gerudo.game__enemy__EnemyCommonParam.bgyml";
pub const IDLE_WAIT: u32 = 3_229_853_217;
pub const IDLE_BATTLE: u32 = 860_217_336;
pub const DEATH_BASE: &str = "Component/DeathParam/Enemy_MiddleBoss_GerudoThief.game__component__DeathParam.bgyml";
pub const DEATH_CLONE: &str = "Component/DeathParam/Enemy_C_Gerudo.game__component__DeathParam.bgyml";
pub const PROCEDURES: &str = "DeathProcedures";
pub const DESTROY: &str = "IsRequestDestruction";
pub const WAIT: &str = "IsWaitForSignal";
pub const DROP: &str = "IsDropItem";
pub const CELL_COST: u64 = 256;
pub const ENABLED: [&str; 11] = ["AncientWeapon", "ChemicalCriticalHitFire", "Crushed", "Drowned", "FallIntoAbyss", "Frozen", "LifeCondition", "LifeDepleted", "PhysicsKinematicCollision", "SideCrushed", "UpperCrushed"];
pub const FROM: &str = "Enemy_Floormaster";
pub const DROP_PARAM_BASE: &str = "Component/DropParam/Enemy_MiddleBoss_GerudoThief.game__component__DropParam.bgyml";
pub const DROP_PARAM_CLONE: &str = "Component/DropParam/Enemy_C_Gerudo.game__component__DropParam.bgyml";
pub const DROP_TABLE_NONE: &str = "Drop/DropTable/DropTable_None.game__drop__DropTable.bgyml";
pub const DROP_SUB_NONE: &str = "Drop/DropSubTable/DropTable_None.game__drop__DropSubTable.bgyml";
pub const DROP_TABLE_CLONE: &str = "Drop/DropTable/Enemy_C_Gerudo.game__drop__DropTable.bgyml";
pub const DROP_SUB_CLONE: &str = "Drop/DropSubTable/Enemy_C_Gerudo.game__drop__DropSubTable.bgyml";
pub const RUPEE: &str = "Obj_Rupee_Red";
pub const RUPEE_COUNT: u32 = 1;
pub const RUPEE_TYPE: u32 = 995_674_644;
pub const SPIN: &str = "AI/Enemy_MiddleBoss_GerudoThief.action.LargeAttack.module.ainb";
pub const SPIN_CLONE: &str = "AI/Enemy_C_Gerudo.action.LargeAttack.module.ainb";
pub const ACTION_ROOT: &str = "AI/Enemy_MiddleBoss_GerudoThief.action.root.ainb";
pub const ACTION_ROOT_CLONE: &str = "AI/Enemy_C_Gerudo.action.root.ainb";
pub const BSA_BASE: &str = "Component/BSAParam/Enemy_MiddleBoss_GerudoThief.game__component__BSAParam.bgyml";
pub const BSA_CLONE: &str = "Component/BSAParam/Enemy_C_Gerudo.game__component__BSAParam.bgyml";
pub const BSA_KEY: &str = "BSARef";
pub const ARREST: &str = "IsRequestArrestEvent";
pub const SET_BOOL: &str = "ExecuteBlackboardSetBool";
pub const NO_RECORD: &str = "IsSetBoolGameDataRecordingDeath";
const RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_Gerudo.json");

pub fn base_of(g: &str) -> Option<&'static str> {
    (g == CLASS).then_some(BASE)
}

pub fn shape() -> Vec<(String, Node)> {
    vec![(NO_RECORD.to_string(), Node::Bool(false))]
}

pub fn thief(g: &str) -> bool {
    g == CLASS || g.contains(FAMILY)
}

pub fn boss_file(name: &str) -> String {
    format!("Game/DungeonBossCommonParam/{name}_01.game__enemy__DungeonBossCommonParam.bgyml")
}

pub fn own() -> [String; 12] {
    [
        actor_file(CLASS),
        table_file(CLASS),
        boss_file(CLASS),
        DEATH_CLONE.to_string(),
        DROP_PARAM_CLONE.to_string(),
        DROP_TABLE_CLONE.to_string(),
        DROP_SUB_CLONE.to_string(),
        PERC_CLONE.to_string(),
        COMMON_CLONE.to_string(),
        SPIN_CLONE.to_string(),
        ACTION_ROOT_CLONE.to_string(),
        BSA_CLONE.to_string(),
    ]
}

pub fn death_table_of(name: &str) -> String {
    respawn::file(name)
}

pub fn death_table() -> String {
    death_table_of(CLASS)
}

pub fn cells(raw: &[u8]) -> Res<usize> {
    match Byml::parse(raw)?.root.get(respawn::CELLS) {
        Some(Node::Map(c)) => Ok(c.len()),
        _ => Err(E::Format("gerudo fighter: a death table has no cell list")),
    }
}

pub fn table_size(rst: &Rst, peer: &str, peer_raw: &[u8], out: &[u8]) -> Res<u32> {
    let have: u64 = rst.get(peer).ok_or_else(|| E::Msg(format!("gerudo fighter: {peer} has no size table entry")))? as u64;
    let more: u64 = cells(out)?.saturating_sub(cells(peer_raw)?) as u64;
    let grow: u64 = rsizetable::align(out.len().saturating_sub(peer_raw.len()) as u64) + CELL_COST * more;
    u32::try_from(have + grow + FILE_MARGIN).map_err(|_| E::Format("gerudo fighter: the death table size does not fit in 32 bits"))
}

pub fn procedures(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let c: &Node = y.root.get(respawn::CELLS).and_then(|c| c.get(respawn::CELL)).ok_or(E::Format("gerudo fighter: the thief death table has no cell for a beaten enemy"))?;
    if c.get(DROP) != Some(&Node::Bool(false)) {
        return Err(E::Msg(format!("gerudo fighter: the thief death table drops something already ({DROP}), the game files differ")));
    }
    let cells: &mut Node = y.root.get_mut(respawn::CELLS).ok_or(E::Format("gerudo fighter: the thief death table has no cell list"))?;
    for r in ENABLED {
        let k: String = format!("{r}___Data");
        if cells.get(&k).is_none() {
            let m: Node = Node::Map(vec![("$type".to_string(), Node::Str(respawn::CELL_TYPE.to_string())), ("ColumnKey".to_string(), Node::Str("Data".to_string())), ("RowKey".to_string(), Node::Str(r.to_string()))]);
            if !cells.set(&k, m) {
                return Err(E::Format("gerudo fighter: the cell list of the thief death table is not a map"));
            }
        }
        let c: &mut Node = cells.get_mut(&k).ok_or(E::Format("gerudo fighter: a cell of the thief death table is missing"))?;
        let ok: bool = c.set(DESTROY, Node::Bool(true)) && c.set(WAIT, Node::Bool(false)) && c.set(DROP, Node::Bool(true)) && c.set(respawn::KEPT, Node::Bool(false)) && c.set(respawn::SAVED, Node::Bool(false));
        if !ok {
            return Err(E::Format("gerudo fighter: a cell of the thief death table is not a map"));
        }
    }
    y.write()
}

pub fn parent_of(p: &str) -> String {
    match p {
        DROP_PARAM_CLONE => DROP_PARAM_BASE.to_string(),
        DROP_TABLE_CLONE => DROP_TABLE_NONE.to_string(),
        DROP_SUB_CLONE => DROP_SUB_NONE.to_string(),
        DEATH_CLONE => DEATH_BASE.to_string(),
        PERC_CLONE => PERC_BASE.to_string(),
        COMMON_CLONE => COMMON_BASE.to_string(),
        SPIN_CLONE => SPIN.to_string(),
        ACTION_ROOT_CLONE => ACTION_ROOT.to_string(),
        BSA_CLONE => BSA_BASE.to_string(),
        _ => p.replace(CLASS, BASE),
    }
}

pub fn stage_with(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, layers: &Layers) -> Res<Made> {
    let r: Recipe = parse(RECIPE).map_err(|e| E::Msg(format!("gerudo fighter recipe: {e}")))?;
    let r: Recipe = layers.resolve(&r).map_err(|e| E::Msg(e.to_string()))?;
    let (mut m, _notes): (Made, Vec<fa::Note>) = fa::stage_layers(rf, have, rst, &r, layers).map_err(|f| E::Msg(f.to_string()))?;
    if let Some(out_pack) = m.outs.iter().find(|o| o.path == pack_of(CLASS)) {
        let raw: Vec<u8> = rf.zs.decompress(&out_pack.z)?;
        let es: Vec<Entry> = sarc::parse(&raw)?;
        for (p, sz) in m.sizes.iter_mut() {
            if let Some(e) = es.iter().find(|e| e.name == *p) {
                let floor: u32 = rst.get(&parent_of(p)).map_or(0, |n| n.saturating_add(rsizetable::align(e.data.len() as u64) as u32));
                *sz = (*sz).max(floor);
            }
        }
    }
    let tp: String = death_table_of(BASE);
    let peer: Vec<u8> = rf.read(&tp)?;
    let traw2: Vec<u8> = match have(&tp) {
        Some(b) => b,
        None => peer.clone(),
    };
    let dt: Vec<u8> = procedures(&traw2)?;
    m.sizes.push((death_table(), table_size(rst, &tp, &peer, &dt)?));
    m.outs.push(Out { path: death_table(), old: 0, new: dt.len(), z: dt });
    Ok(m)
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst) -> Res<Made> {
    stage_with(rf, have, rst, &Layers::default())
}

pub fn sources() -> Vec<String> {
    vec![pack_of(BASE), pack_of(FROM), death_table_of(BASE)]
}

pub fn placed(rf: &mut Romfs, outs: &[Out]) -> Res<Vec<&'static str>> {
    pack::placed_of(rf, outs, &[CLASS])
}

pub fn write(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>, classes: &[&str], layers: &Layers) -> Res<(usize, Vec<fa::StageRecord>)> {
    if !classes.contains(&CLASS) {
        return Ok((0, Vec::new()));
    }
    pack::write_staged_records(rf, pk, rst, "gerudo fighter: no size table", |rf, have, t| stage_with(rf, have, t, layers))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf as PB;
    use crate::ainb::{audit, Ainb};
    use crate::custom_enemies::floormaster_mini::stem;
    use crate::custom_enemies::leevers::sized;
    use crate::custom_enemies::pack::work;
    use crate::pickup_pack::rows::{ACTOR_INFO, GAME_ACTOR_INFO};
    use crate::pickup_pack::tag::TAG;
    use crate::zs;

    fn root() -> Option<PB> {
        let p: PB = std::env::var_os("OOTRR_ROMFS").map(PB::from)?;
        if p.join("Pack/Actor").is_dir() { Some(p) } else { None }
    }

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    fn y(es: &[Entry], p: &str) -> Byml {
        Byml::parse(&sarc::get(es, p).unwrap().data).unwrap()
    }

    fn s(n: &Node, path: &[&str]) -> String {
        let mut c: &Node = n;
        for k in path {
            c = c.get(k).unwrap();
        }
        c.as_str().unwrap_or("").to_string()
    }

    fn base(rf: &mut Romfs) -> Vec<Entry> {
        sarc::parse(&rf.read_zs(&pack_of(BASE)).unwrap()).unwrap()
    }

    fn staged_pack(rf: &mut Romfs) -> (Made, Vec<Entry>) {
        let t: Rst = rsizetable::load(rf).unwrap();
        let m: Made = stage(rf, &none, &t).unwrap();
        let pk: Vec<Entry> = sarc::parse(&rf.zs.decompress(&m.outs[0].z).unwrap()).unwrap();
        (m, pk)
    }

    #[test]
    fn gerudo_fighter_names_and_paths_are_the_clones_own() {
        assert_eq!(work("Actor/X.engine__actor__ActorParam.bgyml"), "Work/Actor/X.engine__actor__ActorParam.gyml");
        assert_eq!(own().len(), 12);
        assert!(own().iter().all(|p| p.contains(CLASS)));
        assert!(death_table().ends_with("_game__death__DeathReasonProcedures.pp__CombinationDataTableData.bgyml") && death_table().contains(CLASS));
        assert!(CLASS.len() <= BASE.len() && !CLASS.starts_with(BASE) && CLASS.starts_with("Enemy_") && !CLASS.contains("MiddleBoss"));
        let d: &crate::enemy_rando::data::Data = crate::enemy_rando::data::data().unwrap();
        assert!(d.kind(CLASS).is_some_and(|k| k.can_be_randomly_placed));
        assert!(d.kinds.iter().filter(|(g, _)| g.starts_with(BASE)).all(|(_, k)| !k.can_be_randomly_placed));
        assert_eq!(parent_of(&actor_file(CLASS)), actor_file(BASE));
        assert_eq!(parent_of(&boss_file(CLASS)), boss_file(BASE));
        assert_eq!(parent_of(&table_file(CLASS)), table_file(BASE));
        assert_eq!((base_of(CLASS), base_of(BASE)), (Some(BASE), None));
        assert_eq!(shape(), vec![(NO_RECORD.to_string(), Node::Bool(false))]);
        assert!(thief(CLASS) && thief("Enemy_MiddleBoss_GerudoThief_03") && !thief("Enemy_IronKnuckle_Silver"));
    }

    #[test]
    fn gerudo_fighter_is_the_only_placeable_thief_and_takes_the_thief_kill_booleans_and_body() {
        let d: &crate::enemy_rando::data::Data = crate::enemy_rando::data::data().unwrap();
        let (k, v) = (d.kind(CLASS).unwrap(), d.kind(BASE).unwrap());
        assert!(k.can_be_randomly_placed && k.can_be_hand_placed && k.cannot_be_placed_reason.is_none());
        assert_eq!(k.base.as_deref(), Some(BASE));
        let mut kd: crate::enemy_rando::data::Dies = k.dies_by.clone();
        assert_eq!((kd.hookshot, v.dies_by.hookshot), (Some(false), None));
        assert_eq!((kd.slingshot, v.dies_by.slingshot), (Some(false), None));
        assert_eq!((kd.boomerang, v.dies_by.boomerang), (Some(false), None));
        kd.hookshot = None;
        kd.slingshot = None;
        kd.boomerang = None;
        assert_eq!((kd, k.rank, k.can_kill.clone(), k.soul.clone(), k.body.clone(), k.needs.clone()), (v.dies_by.clone(), v.rank, v.can_kill.clone(), v.soul.clone(), v.body.clone(), v.needs.clone()));
        assert!(k.outputs.as_ref().is_some_and(|o| o.iter().any(|x| x == "Dead") && o.iter().any(|x| x == "Logic_Alive")));
        let thieves: Vec<&str> = d.kinds.values().filter(|x| thief(&x.id)).map(|x| x.id.as_str()).collect();
        assert!(thieves.len() >= 5, "{thieves:?}");
        for t in thieves {
            assert_eq!(d.can_be_randomly_placed(t), t == CLASS, "{t}");
        }
    }

    #[test]
    fn gerudo_fighter_pack_is_the_thief_pack_plus_its_own_files_and_the_spin_graph() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        assert!(!r.join(pack_of(CLASS)).is_file());
        let b: Vec<Entry> = base(&mut rf);
        let (_, back): (Made, Vec<Entry>) = staged_pack(&mut rf);
        assert_eq!(back.len(), b.len() + 23);
        for e in &b {
            assert_eq!(sarc::get(&back, &e.name).map(|x| &x.data), Some(&e.data), "{}", e.name);
        }
        let a: Byml = y(&back, &actor_file(CLASS));
        assert_eq!(s(&a.root, &["$parent"]), "Work/Actor/Enemy_MiddleBoss_GerudoThief.engine__actor__ActorParam.gyml");
        assert_eq!(s(&a.root, &["Components", "BattlePresentationRef"]), SHOW);
        assert_eq!(s(&a.root, &["Components", DEATH_KEY]), format!("?{DEATH_CLONE}"));
        assert_eq!(s(&a.root, &["Components", DROP_KEY]), format!("?{DROP_PARAM_CLONE}"));
        assert_eq!(s(&a.root, &["Components", "GameParameterTableRef"]), format!("?{}", table_file(CLASS)));
        assert_eq!(s(&a.root, &["Components", PERC_KEY]), format!("?{PERC_CLONE}"));
        assert_eq!(s(&a.root, &["Components", BSA_KEY]), format!("?{BSA_CLONE}"));
        let Some(Node::Map(c)) = a.root.get("Components") else { panic!() };
        assert_eq!(c.len(), 9);
        let t: Byml = y(&back, &table_file(CLASS));
        assert_eq!(s(&t.root, &["Components", "DungeonBossCommonParam"]), format!("?{}", boss_file(CLASS)));
        assert_eq!(s(&t.root, &["Components", "EnemyCommonParam"]), format!("?{COMMON_CLONE}"));
        let d: Byml = y(&back, DEATH_CLONE);
        assert_eq!(s(&d.root, &[PROCEDURES]), work(&death_table()));
        assert_eq!(s(&d.root, &["$parent"]), s(&y(&b, DEATH_BASE).root, &["$parent"]));
    }

    #[test]
    fn gerudo_fighter_boss_parameters_keep_both_event_keys_and_conditions_with_blank_names() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let b: Vec<Entry> = base(&mut rf);
        let (_, pk): (Made, Vec<Entry>) = staged_pack(&mut rf);
        let old: Byml = y(&b, &boss_file(BASE));
        let new: Byml = y(&pk, &boss_file(CLASS));
        let (ev_old, ev_new): (&Node, &Node) = (old.root.get(EVENTS).unwrap(), new.root.get(EVENTS).unwrap());
        for k in KEYS {
            assert_eq!(s(ev_new, &[k, EVENT_NAME]), "");
            assert!(!s(ev_old, &[k, EVENT_NAME]).is_empty());
            assert_eq!(ev_new.get(k).and_then(|e| e.get("EventStartConditionType")), ev_old.get(k).and_then(|e| e.get("EventStartConditionType")));
            assert!(ev_new.get(k).and_then(|e| e.get(DREAM_NAME)).is_none());
        }
        assert_eq!(ev_new.get("Death").and_then(|e| e.get("EventStartConditionType")), Some(&Node::U32(2_204_074_072)));
        assert_eq!(ev_new.get("Arrest").and_then(|e| e.get("EventStartConditionType")), Some(&Node::U32(541_910_881)));
        let txt: String = format!("{:?}", new.root);
        assert!(!txt.contains("GerudoFortress") && !txt.contains("MiddleBoss"));
        assert_eq!(s(&new.root, &["$parent"]), s(&old.root, &["$parent"]));
    }

    #[test]
    fn gerudo_fighter_spin_attack_can_no_longer_set_the_arrest_request() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let b: Vec<Entry> = base(&mut rf);
        let (_, pk): (Made, Vec<Entry>) = staged_pack(&mut rf);
        let was: Ainb = Ainb::parse(&sarc::get(&b, SPIN).unwrap().data).unwrap();
        let now: Ainb = Ainb::parse(&sarc::get(&pk, SPIN_CLONE).unwrap().data).unwrap();
        assert_eq!(crate::ainb::title(&now), Some(stem(SPIN_CLONE)));
        assert!(audit(&now).is_empty());
        let sets = |a: &Ainb| -> Vec<usize> { a.find_els(SET_BOOL).into_iter().filter(|i| a.prop_str(*i, "BlackboardKey") == Some(ARREST)).collect() };
        let (w, n): (Vec<usize>, Vec<usize>) = (sets(&was), sets(&now));
        assert_eq!((w.len(), n.len()), (1, 1));
        assert!(was.parent_of(w[0]).is_ok());
        assert!(now.parent_of(n[0]).is_err(), "the arrest request still has a parent");
        assert_eq!(was.els.len(), now.els.len());
        let diff: usize = (0..was.params.len()).filter(|i| was.params[*i] != now.params[*i]).count();
        assert_eq!(diff, 1);
    }

    #[test]
    fn gerudo_fighter_death_table_drops_and_never_waits_in_every_enabled_cell_and_changes_nothing_else() {
        let Some(r) = root() else { return };
        let rf: Romfs = Romfs::open(&r).unwrap();
        let tp: String = death_table_of(BASE);
        let game_raw: Vec<u8> = rf.read(&tp).unwrap();
        let made: Vec<u8> = procedures(&game_raw).unwrap();
        let game: Byml = Byml::parse(&game_raw).unwrap();
        let got: Byml = Byml::parse(&made).unwrap();
        assert_eq!(got.write().unwrap(), made);
        assert_eq!(s(&got.root, &["$parent"]), s(&game.root, &["$parent"]));
        let (Some(Node::Map(want)), Some(Node::Map(cs))) = (game.root.get(respawn::CELLS), got.root.get(respawn::CELLS)) else { panic!() };
        let keys: Vec<String> = ENABLED.iter().map(|r| format!("{r}___Data")).collect();
        for k in &keys {
            let c: &Node = got.root.get(respawn::CELLS).and_then(|c| c.get(k)).unwrap();
            assert_eq!(c.get(DROP), Some(&Node::Bool(true)), "{k}");
            assert_eq!(c.get(WAIT), Some(&Node::Bool(false)), "{k}");
            assert_eq!(c.get(DESTROY), Some(&Node::Bool(true)), "{k}");
            assert_eq!(c.get(respawn::KEPT), Some(&Node::Bool(false)), "{k}");
            assert_eq!(c.get(respawn::SAVED), Some(&Node::Bool(false)), "{k}");
            assert_eq!(c.get("$type").and_then(|t| t.as_str()), Some(respawn::CELL_TYPE), "{k}");
        }
        let life: &Node = got.root.get(respawn::CELLS).and_then(|c| c.get(respawn::CELL)).unwrap();
        assert_eq!(life.get("DeathProcedure"), Some(&Node::U32(3_265_626_599)));
        for (k, v) in want {
            if !keys.contains(k) {
                assert_eq!(got.root.get(respawn::CELLS).and_then(|c| c.get(k)).unwrap(), v, "{k}");
            }
        }
        assert_eq!(cs.len(), want.len() + keys.iter().filter(|k| !want.iter().any(|(n, _)| n == *k)).count());
    }

    #[test]
    fn gerudo_fighter_every_enabled_death_reason_after_inheritance_is_on_the_list() {
        let Some(r) = root() else { return };
        let rf: Romfs = Romfs::open(&r).unwrap();
        let mut merged: Vec<(String, bool)> = Vec::new();
        for t in ["Default", "EnemyCommon", BASE] {
            let y: Byml = Byml::parse(&rf.read(&death_table_of(t)).unwrap()).unwrap();
            let Some(Node::Map(c)) = y.root.get(respawn::CELLS) else { panic!() };
            for (k, v) in c {
                if let Some(Node::Bool(b)) = v.get("IsIgnoreThisDeathReason") {
                    match merged.iter_mut().find(|(n, _)| n == k) {
                        Some(e) => e.1 = *b,
                        None => merged.push((k.clone(), *b)),
                    }
                } else if !merged.iter().any(|(n, _)| n == k) {
                    merged.push((k.clone(), false));
                }
            }
        }
        let mut on: Vec<String> = merged.into_iter().filter(|(_, i)| !*i).map(|(k, _)| k.trim_end_matches("___Data").to_string()).collect();
        on.sort();
        let mut want: Vec<String> = ENABLED.iter().map(|r| r.to_string()).collect();
        want.sort();
        assert_eq!(on, want);
    }

    fn game_tables(r: &PB) -> Vec<(String, Vec<u8>)> {
        let mut out: Vec<(String, Vec<u8>)> = Vec::new();
        for e in fs::read_dir(r.join(respawn::DIR)).unwrap() {
            let n: String = e.unwrap().file_name().to_string_lossy().to_string();
            if n.ends_with(respawn::EXT) {
                let p: String = format!("{}{n}", respawn::DIR);
                out.push((p.clone(), fs::read(r.join(&p)).unwrap()));
            }
        }
        out.sort();
        out
    }

    #[test]
    fn gerudo_fighter_death_table_size_covers_what_every_game_table_of_its_length_and_cells_needs() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let t: Rst = rsizetable::load(&mut rf).unwrap();
        let tp: String = death_table_of(BASE);
        let peer: Vec<u8> = rf.read(&tp).unwrap();
        let all: Vec<(String, Vec<u8>)> = game_tables(&r);
        assert!(all.len() > 100);
        let mut n: usize = 0;
        for (p, b) in &all {
            let Some(want) = t.get(p) else { continue };
            let per: i64 = want as i64 - b.len() as i64 - 240 * cells(b).unwrap() as i64;
            assert!((5040..5400).contains(&per), "{p}: {per}");
            let got: u32 = table_size(&t, p, b, b).unwrap() - FILE_MARGIN as u32;
            assert_eq!(got, want, "{p}");
            n += 1;
        }
        assert!(n > 100);
        let made: Vec<u8> = procedures(&peer).unwrap();
        let need: u64 = made.len() as u64 + 5400 + 240 * cells(&made).unwrap() as u64;
        let have: u32 = table_size(&t, &tp, &peer, &made).unwrap();
        assert!(have as u64 >= need + 512, "{have} < {need}");
        assert!(cells(&made).unwrap() > cells(&peer).unwrap());
    }

    #[test]
    fn gerudo_fighter_death_table_uses_only_fields_and_kinds_the_game_tables_use() {
        let Some(r) = root() else { return };
        let mut fields: Vec<(String, std::mem::Discriminant<Node>)> = Vec::new();
        for (_, b) in game_tables(&r) {
            let y: Byml = Byml::parse(&b).unwrap();
            let Some(Node::Map(c)) = y.root.get(respawn::CELLS) else { continue };
            for (_, v) in c {
                let Node::Map(m) = v else { panic!() };
                for (k, x) in m {
                    if !fields.iter().any(|(n, _)| n == k) {
                        fields.push((k.clone(), std::mem::discriminant(x)));
                    }
                }
            }
        }
        let peer: Vec<u8> = fs::read(r.join(death_table_of(BASE))).unwrap();
        let made: Vec<u8> = procedures(&peer).unwrap();
        let y: Byml = Byml::parse(&made).unwrap();
        let Some(Node::Map(c)) = y.root.get(respawn::CELLS) else { panic!() };
        for (k, v) in c {
            let Node::Map(m) = v else { panic!("{k}") };
            let names: Vec<&str> = m.iter().map(|(n, _)| n.as_str()).collect();
            let mut sorted: Vec<&str> = names.clone();
            sorted.sort();
            assert_eq!(names, sorted, "{k}");
            assert_eq!(v.get("$type").and_then(|t| t.as_str()), Some(respawn::CELL_TYPE), "{k}");
            for (n, x) in m {
                let kind: Option<&std::mem::Discriminant<Node>> = fields.iter().find(|(f, _)| f == n).map(|(_, d)| d);
                assert_eq!(kind, Some(&std::mem::discriminant(x)), "{k} {n}");
            }
        }
    }

    #[test]
    fn gerudo_fighter_drops_one_red_rupee_from_its_own_table() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let b: Vec<Entry> = base(&mut rf);
        let (_, es): (Made, Vec<Entry>) = staged_pack(&mut rf);
        let sub: Byml = y(&es, DROP_SUB_CLONE);
        let items: &[Node] = sub.root.get("Items").and_then(|i| i.as_arr()).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(s(&items[0], &["DropActorName"]), "Work/Actor/Obj_Rupee_Red.engine__actor__ActorParam.gyml");
        assert_eq!(items[0].get("DropCreateCount"), Some(&Node::U32(RUPEE_COUNT)));
        assert_eq!(items[0].get("DropProbability"), Some(&Node::I32(100)));
        assert_eq!(items[0].get("Type"), Some(&Node::U32(RUPEE_TYPE)));
        let table: Byml = y(&es, DROP_TABLE_CLONE);
        assert_eq!(table.root.get("SubTableList"), Some(&Node::Arr(vec![Node::Str(work(DROP_SUB_CLONE))])));
        let param: Byml = y(&es, DROP_PARAM_CLONE);
        assert_eq!(param.root.get("DropTableResourceList"), Some(&Node::Arr(vec![Node::Str(work(DROP_TABLE_CLONE))])));
        assert_eq!(s(&param.root, &["$parent"]), s(&y(&b, DROP_PARAM_BASE).root, &["$parent"]));
        let pack: Vec<Entry> = sarc::parse(&rf.read_zs(&pack_of(RUPEE)).unwrap()).unwrap();
        assert!(pack.iter().any(|e| e.name == actor_file(RUPEE)));
    }

    #[test]
    fn gerudo_fighter_staging_sizes_every_new_file_and_leaves_the_thief_pack_alone() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let t: Rst = rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &none, &t).unwrap();
        let want: Vec<String> = vec![pack_of(CLASS), ACTOR_INFO.to_string(), GAME_ACTOR_INFO.to_string(), TAG.to_string(), death_table()];
        assert_eq!(m.outs.iter().map(|o| o.path.clone()).collect::<Vec<String>>(), want);
        assert!(m.grown.is_empty());
        assert_eq!(m.sizes.len(), 25);
        for (p, sz) in &m.sizes {
            assert!(*sz > 0 && t.get(p).is_none(), "{p}");
        }
        let pk: Vec<Entry> = sarc::parse(&rf.zs.decompress(&m.outs[0].z).unwrap()).unwrap();
        assert!(own().iter().all(|p| sarc::get(&pk, p).is_some()));
        for p in own() {
            let len: usize = sarc::get(&pk, &p).unwrap().data.len();
            let have: u32 = m.sizes.iter().find(|(n, _)| *n == p).map(|(_, z)| *z).unwrap();
            let parent: u32 = t.get(&parent_of(&p)).unwrap();
            assert!(have as usize >= len && have >= parent, "{p} {have} {len} {parent}");
        }
        let o: &Out = m.outs.iter().find(|o| o.path == death_table()).unwrap();
        assert!(rf.read(&o.path).is_err() && t.get(&o.path).is_none());
        let peer: u32 = t.get(&death_table_of(BASE)).unwrap();
        let mine: u32 = m.sizes.iter().find(|(p, _)| p == &o.path).map(|(_, z)| *z).unwrap();
        assert!(mine as usize >= o.new + 5 * 1024 && mine >= peer, "{mine}");
        let mut rst: Rst = rsizetable::load(&mut rf).unwrap();
        sized(&mut rf, &mut rst, &m).unwrap();
        assert_eq!(rst.get(&o.path), Some(mine));
        assert!(!m.outs.iter().any(|o| o.path == pack_of(BASE)));
    }

    #[test]
    fn gerudo_fighter_takes_the_scaled_life_and_attack_of_the_staged_thief_pack() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let o: crate::difficulty::Opts = crate::difficulty::Opts { health: 50, damage: 200, ..crate::difficulty::Opts::default() };
        let outs: Vec<Out> = crate::difficulty::stage(&mut rf, &o, &none, "seed").unwrap();
        let staged: Out = outs.into_iter().find(|x| x.path == pack_of(BASE)).unwrap();
        let t: Rst = rsizetable::load(&mut rf).unwrap();
        let have = |p: &str| -> Option<Vec<u8>> { if p == pack_of(BASE) { Some(staged.z.clone()) } else { None } };
        let m: Made = stage(&mut rf, &have, &t).unwrap();
        let clone: Vec<Entry> = sarc::parse(&rf.zs.decompress(&m.outs[0].z).unwrap()).unwrap();
        let plain: Vec<Entry> = base(&mut rf);
        let life: String = format!("{}{BASE}{}", crate::difficulty::stats::LIFE_DIR, crate::difficulty::stats::LIFE_EXT);
        let atk: String = format!("{}{BASE}{}", crate::difficulty::stats::ATTACK_DIR, crate::difficulty::stats::ATTACK_EXT);
        let hp = |es: &[Entry]| -> i32 { if let Some(Node::I32(v)) = y(es, &life).root.get("MaxLife") { *v } else { panic!() } };
        assert_eq!(hp(&plain), 18);
        assert_eq!(hp(&clone), 9);
        assert_ne!(sarc::get(&clone, &atk).unwrap().data, sarc::get(&plain, &atk).unwrap().data);
    }

    #[test]
    fn gerudo_fighter_is_staged_only_when_a_built_map_names_it() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let f: &str = "Banc/HyruleField/HyruleField_Child_Static.bcett.byml.zs";
        let mut y: Byml = rf.read_byml(f).unwrap();
        let raw: Vec<u8> = y.write().unwrap();
        let plain_out: Out = Out { path: f.to_string(), old: 0, new: raw.len(), z: zs::compress_raw(&raw, Some(crate::staging::BANC_DICT)).unwrap() };
        assert!(placed(&mut rf, &[plain_out]).unwrap().is_empty());
        let list: &mut Vec<Node> = y.root.get_mut("Actors").and_then(|l| l.as_arr_mut()).unwrap();
        let mut a: Node = list[0].clone();
        a.set("Gyaml", Node::Str(CLASS.to_string()));
        list.push(a);
        let raw2: Vec<u8> = y.write().unwrap();
        let out: Out = Out { path: f.to_string(), old: 0, new: raw2.len(), z: zs::compress_raw(&raw2, Some(crate::staging::BANC_DICT)).unwrap() };
        assert_eq!(placed(&mut rf, &[out]).unwrap(), vec![CLASS]);
    }

    #[test]
    fn bug_gerudo_fighter_uses_occluded_sight_instead_of_through_wall_system_range() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let b: Vec<Entry> = base(&mut rf);
        let (_, pk): (Made, Vec<Entry>) = staged_pack(&mut rf);
        let old: Byml = y(&b, PERC_BASE);
        assert_eq!(old.root.get("IsForceSystemRange"), Some(&Node::Bool(true)));
        assert_eq!(old.root.get("UseSight"), Some(&Node::Bool(false)));
        let now: Byml = y(&pk, PERC_CLONE);
        assert_eq!(now.root.get("IsForceSystemRange"), Some(&Node::Bool(false)));
        assert_eq!(now.root.get("ForceSystemRange"), Some(&Node::F32(PERC_RANGE)));
        assert_eq!(now.root.get("UseSight"), Some(&Node::Bool(true)));
        assert_eq!(now.root.get("UseIntuition"), Some(&Node::Bool(true)));
        let sight: &Node = now.root.get("SightParam").unwrap();
        assert_eq!(sight.get("DiscoverAngle"), Some(&Node::F32(PERC_ANGLE)));
        assert_eq!(sight.get("DiscoverHorizontalRange"), Some(&Node::F32(PERC_RANGE)));
        assert_eq!(sight.get("DiscoverVerticalCloseRangeMin"), Some(&Node::F32(-10.0)));
        assert_eq!(sight.get("DiscoverVerticalCloseRangeMax"), Some(&Node::F32(10.0)));
        assert_eq!(sight.get("DiscoverVerticalRangeMax"), Some(&Node::F32(10.0)));
        assert_eq!(sight.get("IsAlertEnabled"), Some(&Node::Bool(false)));
        assert_eq!(sight.get("IsCastRayForSightOcclusion"), Some(&Node::Bool(true)));
        assert_eq!(sight.get("TrackOffset").and_then(|o| o.get("Y")), Some(&Node::F32(1.0)));
        let cold: Byml = y(&b, COMMON_BASE);
        assert_eq!(cold.root.get("SelectIdleBrainVerbDefault"), Some(&Node::U32(IDLE_BATTLE)));
        assert_eq!(cold.root.get("IsReturnToHomePosition"), Some(&Node::Bool(false)));
        assert_eq!(cold.root.get("InvalidChangeToInaccessible"), Some(&Node::Bool(true)));
        let cnow: Byml = y(&pk, COMMON_CLONE);
        assert_eq!(cnow.root.get("SelectIdleBrainVerbDefault"), Some(&Node::U32(IDLE_WAIT)));
        assert_eq!(cnow.root.get("IsReturnToHomePosition"), Some(&Node::Bool(true)));
        assert_eq!(cnow.root.get("InvalidChangeToInaccessible"), Some(&Node::Bool(false)));
    }

    #[test]
    fn feat_gerudo_fighter_baseline_unlocks_step3_hurts_other_enemies_and_blocks_slingshot_boomerang() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let (_, pk): (Made, Vec<Entry>) = staged_pack(&mut rf);
        let bsa: Byml = y(&pk, BSA_CLONE);
        let sched_path: String = s(&bsa.root, &["SchedulerParamPath"]).trim_start_matches("Work/").replace(".gyml", ".bgyml");
        let sched: Byml = y(&pk, &sched_path);
        let asc_ref: &str = sched.root.get("BrainVerbs").and_then(Node::as_arr).unwrap()[0].get("ActionSeqContainer").and_then(Node::as_str).unwrap();
        let asc_path: String = asc_ref.trim_start_matches("Work/").replace(".gyml", ".bgyml");
        let asc: Byml = y(&pk, &asc_path);
        let seq: &Node = &asc.root.get("ActionSeqs").and_then(Node::as_arr).unwrap()[0];
        let step3: &str = "Work/Game/BSA/ActionVerbContainerSelector/Enemy_MiddleBoss_GerudoThief_LandBattle_Step3.game__bsa__ActionVerbContainerSelector.gyml";
        let step3_low: &str = "Work/Game/BSA/ActionVerbContainerSelector/Enemy_MiddleBoss_GerudoThief_LandBattle_Step3_LowLife.game__bsa__ActionVerbContainerSelector.gyml";
        assert_eq!(seq.get("ActionVerbContainerSelectorPath").and_then(Node::as_str), Some(step3));
        for k in ["Step1", "Step2", "Step3"] {
            assert_eq!(seq.get("AddActionVerbContSelectorPaths").and_then(|m| m.get(k)).and_then(Node::as_str), Some(step3), "{k}");
        }
        for k in ["Step0_LowLife", "Step1_LowLife", "Step2_LowLife", "Step3_LowLife"] {
            assert_eq!(seq.get("AddActionVerbContSelectorPaths").and_then(|m| m.get(k)).and_then(Node::as_str), Some(step3_low), "{k}");
        }

        let sh: Byml = y(&pk, &format!("Component/SensorHitParam/{CLASS}.game__component__SensorHitParam.bgyml"));
        let bl: &[Node] = sh.root.get("DamageBlackList").and_then(Node::as_arr).unwrap();
        assert!(!bl.is_empty());
        let ap: Byml = y(&pk, &format!("GameBalance/AttackParam/{CLASS}.game__gamebalance__AttackParam.bgyml"));
        let atk_arr: &[Node] = ap.root.get("AttackParams").and_then(Node::as_arr).unwrap();
        assert!(atk_arr.iter().all(|item| item.get("ForceOverwriteAffiliation") == Some(&Node::U32(3_418_411_509))));
        let rb_e: &Entry = pk.iter().find(|e| e.name.contains("_AtkAll_")).unwrap();
        let rb: Byml = Byml::parse(&rb_e.data).unwrap();
        assert_eq!(rb.root.get("LayerSensor").and_then(Node::as_str), Some("AttackAll"));
        let cc_e: &Entry = pk.iter().find(|e| e.name.contains("_AttackAllReceipt_")).unwrap();
        let cc: Byml = Byml::parse(&cc_e.data).unwrap();
        assert_eq!(cc.root.get("LayerHitMask").and_then(Node::as_str), Some("AttackAllReceipt"));

        let life: Byml = y(&pk, &format!("Component/LifeParam/{CLASS}.game__component__LifeParam.bgyml"));
        let dmg_path: String = s(&life.root, &["DamageParameters"]).trim_start_matches("Work/").replace(".gyml", ".bgyml");
        let dmg: Byml = y(&pk, &dmg_path);
        let Node::Hash(rates) = dmg.root.get("ExternalDamageParameters").unwrap().get("DamageRates").unwrap() else { panic!() };
        assert_eq!(rates.iter().find(|(k, _)| *k == 0x7a70_6ca7).map(|(_, v)| v), Some(&Node::F32(0.0)));
        assert_eq!(rates.iter().find(|(k, _)| *k == 0xd1b7_e25f).map(|(_, v)| v), Some(&Node::F32(0.0)));
    }

    #[test]
    fn feat_gerudo_thief_enhanced_kit_applies_to_all_four_fortress_encounters_and_custom_clone() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let t: Rst = rsizetable::load(&mut rf).unwrap();
        let enh: Layers = Layers::enhanced(true);
        let m: Made = stage_with(&mut rf, &none, &t, &enh).unwrap();
        let pk: Vec<Entry> = sarc::parse(&rf.zs.decompress(&m.outs[0].z).unwrap()).unwrap();
        let ar: Ainb = Ainb::parse(&sarc::get(&pk, ACTION_ROOT_CLONE).unwrap().data).unwrap();
        assert!(audit(&ar).is_empty());
        for cmd in ["BasicAttack:FeintShort", "BasicAttack:FeintLong", "BasicAttack:CoilLeap", "BasicAttack:BladeWave"] {
            assert!(ar.cmd_root(cmd).is_some(), "{CLASS} missing {cmd}");
        }
        let bsa: Byml = y(&pk, BSA_CLONE);
        let sched_path: String = s(&bsa.root, &["SchedulerParamPath"]).trim_start_matches("Work/").replace(".gyml", ".bgyml");
        let sched: Byml = y(&pk, &sched_path);
        let asc_ref: &str = sched.root.get("BrainVerbs").and_then(Node::as_arr).unwrap()[0].get("ActionSeqContainer").and_then(Node::as_str).unwrap();
        let asc: Byml = y(&pk, &asc_ref.trim_start_matches("Work/").replace(".gyml", ".bgyml"));
        let seq: &Node = &asc.root.get("ActionSeqs").and_then(Node::as_arr).unwrap()[0];
        assert_eq!(seq.get("IsGuardRunByAiming"), Some(&Node::Bool(true)));
        assert_eq!(seq.get("AttackPermissionLimit"), Some(&Node::I32(1)));

        let recipes: Vec<Recipe> = crate::custom_enemies::shipped_in_place().unwrap();
        for enemy in [BASE, "Enemy_MiddleBoss_GerudoThief_02", "Enemy_MiddleBoss_GerudoThief_03", "Enemy_MiddleBoss_GerudoThief_04"] {
            let rec: &Recipe = recipes.iter().find(|x| x.enemy == enemy).unwrap();
            let resolved: Recipe = enh.resolve(rec).unwrap();
            let (made, _): (Made, Vec<fa::Note>) = fa::stage_layers(&mut rf, &none, &t, &resolved, &enh).unwrap();
            let es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&made.outs[0].z).unwrap()).unwrap();
            let a_ref: String = s(&y(&es, &actor_file(enemy)).root, &["Components", BSA_KEY]).trim_start_matches('?').to_string();
            let ar_ref: String = s(&y(&es, &a_ref).root, &["ActionSlotMainAin"]).trim_start_matches("Work/AI/Root/Enemy/").replace(".ain", ".ainb");
            let ar_i: Ainb = Ainb::parse(&sarc::get(&es, &format!("AI/{ar_ref}")).unwrap().data).unwrap();
            assert!(audit(&ar_i).is_empty(), "{enemy} audit failed");
            for cmd in ["BasicAttack:FeintShort", "BasicAttack:FeintLong", "BasicAttack:CoilLeap", "BasicAttack:BladeWave"] {
                assert!(ar_i.cmd_root(cmd).is_some(), "{enemy} missing {cmd}");
            }
        }
    }
}
