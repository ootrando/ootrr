use crate::ainb::build::{Spec, QUERY};
use crate::ainb::Ainb;
use crate::ap::saved::add_bools;
use crate::byml::{Byml, Node};
use crate::difficulty::gates::{BOOL, INT, STR};
use crate::difficulty::hook::flag;
use crate::error::Res;

#[cfg(test)]
mod proof;

pub const PREFIX: &str = "Ootrr_";
pub const GET: &str = "QueryGetNonStructGameDataBool";
pub const PUT: &str = "OneShotSetNonStructGameDataBool";
pub const LOGIC_GET: &str = crate::gerudo_card::GET_BOOL;
pub const LOGIC_SET: &str = "TriggerGameDataSetBoolTrue";
pub const LOGIC_NAME: &str = "GameDataNameBool";
pub const LOGIC_INDEX: &str = "GameDataArrayIndex";
pub const DRIVE: &str = "IsDrive";
const SAVE_FILE: u32 = 0;

fn num(n: &Node) -> Option<u32> {
    match n {
        Node::U32(x) => Some(*x),
        Node::I32(x) => Some(*x as u32),
        _ => None,
    }
}

fn bools(y: &Byml) -> &[Node] {
    y.root.get("Data").and_then(|d| d.get("Bool")).and_then(|l| l.as_arr()).unwrap_or(&[])
}

pub fn hash(name: &str) -> u32 {
    crate::ap::saved::hash(name)
}

pub fn name(kind: &str, map: &str, id: u64) -> String {
    format!("{PREFIX}{kind}_{map}_{id:016x}")
}

pub fn has(y: &Byml, name: &str) -> bool {
    let h: u32 = hash(name);
    bools(y).iter().any(|b| b.get("Hash").and_then(num) == Some(h) && b.get("SaveFileIndex").and_then(num) == Some(SAVE_FILE))
}

pub fn register(y: &mut Byml, names: &[&str]) -> Res<usize> {
    let mut fresh: Vec<String> = Vec::new();
    for n in names {
        if !has(y, n) && !fresh.iter().any(|f| f == n) {
            fresh.push(n.to_string());
        }
    }
    add_bools(y, &fresh)
}

pub fn register_list(raw: &[u8], names: &[&str]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    register(&mut y, names)?;
    y.write()
}

pub fn read(a: &mut Ainb, name: &str, seed: &str) -> Res<usize> {
    let k: Vec<u8> = a.pool.add(name).to_le_bytes().to_vec();
    let mut g: Spec = Spec::node(GET, seed)
        .prop(1, "DispError", flag(false))
        .prop(1, "OutputOnlyOnEnter", flag(false))
        .constant(0, "GameDataIndex", (-1i32).to_le_bytes().to_vec())
        .constant(1, "IsDirect", flag(false))
        .constant(3, "GameDataFullName", k)
        .out(1, "Value");
    g.role = QUERY;
    a.add_node(&g)
}

pub fn write(a: &mut Ainb, name: &str, seed: &str, v: bool) -> Res<usize> {
    let k: Vec<u8> = a.pool.add(name).to_le_bytes().to_vec();
    a.add_node(
        &Spec::node(PUT, seed)
            .prop(1, "ExecuteEveryFrame", flag(false))
            .constant(0, "GameDataIndex", (-1i32).to_le_bytes().to_vec())
            .constant(1, "Value", flag(v))
            .constant(3, "GameDataFullName", k),
    )
}

pub fn presence(name: &str, lazy: bool, negate: bool) -> Node {
    Node::Map(vec![
        ("FlagName".to_string(), Node::Str(name.to_string())),
        ("IsCheckLazy".to_string(), Node::Bool(lazy)),
        ("IsNegation".to_string(), Node::Bool(negate)),
    ])
}

pub fn logic_get(a: &mut Ainb, name: &str, seed: &str) -> Res<usize> {
    let n: Vec<u8> = a.pool.add(name).to_le_bytes().to_vec();
    let mut s: Spec = Spec::node(LOGIC_GET, seed).idle(INT, LOGIC_INDEX, (-1i32).to_le_bytes().to_vec()).constant(STR, LOGIC_NAME, n).out(BOOL, "Bool");
    s.role = QUERY;
    a.add_node(&s)
}

pub fn logic_set(a: &mut Ainb, name: &str, seed: &str, from: usize, at: i16) -> Res<usize> {
    let n: Vec<u8> = a.pool.add(name).to_le_bytes().to_vec();
    let mut s: Spec = Spec::node(LOGIC_SET, seed).idle(INT, LOGIC_INDEX, (-1i32).to_le_bytes().to_vec()).linked(BOOL, DRIVE, from, at).constant(STR, LOGIC_NAME, n);
    s.role = QUERY;
    a.add_node(&s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::show::show;
    use crate::ap::saved::{row as saved_row, ROW_BYTES};
    use crate::chest_slot::LIST;
    use crate::difficulty::gates::GRAPH as SOURCE;
    use crate::romfs::Romfs;
    use crate::sarc::{self, Entry as SEntry};
    use std::path::PathBuf as PB;

    const FLAG: &str = "Ootrr_Sample_01";
    const WIDE: &str = "Bool64bitKey";

    fn bool_row(h: u32, file: i32, reset: i32) -> Node {
        Node::Map(vec![
            ("DefaultValue".to_string(), Node::Bool(false)),
            ("Hash".to_string(), Node::U32(h)),
            ("ResetTypeValue".to_string(), Node::I32(reset)),
            ("SaveFileIndex".to_string(), Node::I32(file)),
        ])
    }

    fn sized(v: &[i32]) -> Node {
        Node::Arr(v.iter().map(|x| Node::I32(*x)).collect())
    }

    fn small() -> Byml {
        let data: Node = Node::Map(vec![
            ("Bool".to_string(), Node::Arr(vec![bool_row(5, -1, 0), bool_row(7, 0, 8), bool_row(9, 0, 8)])),
            ("Int".to_string(), Node::Arr(vec![Node::Map(vec![("Hash".to_string(), Node::U32(11))])])),
            (WIDE.to_string(), Node::Arr(vec![Node::Map(vec![("Hash".to_string(), Node::U64(hash("Ootrr_Wide") as u64))])])),
        ]);
        let meta: Node = Node::Map(vec![
            ("AllDataSaveOffset".to_string(), Node::I32(1000)),
            ("AllDataSaveSize".to_string(), Node::I32(2000)),
            ("SaveDataOffsetPos".to_string(), sized(&[100, 200])),
            ("SaveDataSize".to_string(), sized(&[300, 400])),
        ]);
        Byml { root: Node::Map(vec![("Data".to_string(), data), ("MetaData".to_string(), meta)]), version: 2, big: false }
    }

    fn meta(y: &Byml, k: &str) -> Vec<i32> {
        match y.root.get("MetaData").unwrap().get(k).unwrap() {
            Node::I32(x) => vec![*x],
            Node::Arr(a) => a.iter().map(|n| if let Node::I32(x) = n { *x } else { panic!() }).collect(),
            _ => panic!(),
        }
    }

    #[test]
    fn a_new_name_is_appended_as_a_copy_of_a_saved_bool_and_the_sizes_grow() {
        let mut y: Byml = small();
        let before: Vec<Node> = bools(&y).to_vec();
        assert_eq!(register(&mut y, &[FLAG]).unwrap(), 1);
        let now: &[Node] = bools(&y);
        assert_eq!(now.len(), 4);
        assert_eq!(&now[..3], &before[..]);
        assert_eq!(now[3], bool_row(hash(FLAG), 0, 8));
        assert_eq!(now[3], saved_row(FLAG));
        assert!(has(&y, FLAG));
        assert!(!has(&small(), FLAG));
        assert_eq!(meta(&y, "AllDataSaveOffset"), vec![1008]);
        assert_eq!(meta(&y, "AllDataSaveSize"), vec![2008]);
        assert_eq!(meta(&y, "SaveDataOffsetPos"), vec![108, 200]);
        assert_eq!(meta(&y, "SaveDataSize"), vec![308, 400]);
    }

    #[test]
    fn registering_twice_changes_nothing_more_and_several_names_grow_by_eight_each() {
        let mut y: Byml = small();
        register(&mut y, &[FLAG]).unwrap();
        let once: Byml = y.clone();
        assert_eq!(register(&mut y, &[FLAG]).unwrap(), 0);
        assert_eq!(y, once);
        let mut z: Byml = small();
        assert_eq!(register(&mut z, &["A_One", "A_Two", "A_One"]).unwrap(), 2);
        assert_eq!(bools(&z).len(), 5);
        assert_eq!(meta(&z, "SaveDataSize"), vec![316, 400]);
        assert_eq!(meta(&z, "AllDataSaveSize"), vec![2016]);
    }

    #[test]
    fn a_hash_that_any_other_entry_already_uses_is_refused() {
        let mut y: Byml = small();
        let h: u32 = hash(FLAG);
        y.root.get_mut("Data").unwrap().get_mut("Int").unwrap().as_arr_mut().unwrap().push(Node::Map(vec![("Hash".to_string(), Node::U32(h))]));
        let before: Byml = y.clone();
        assert!(register(&mut y, &[FLAG]).is_err());
        assert_eq!(y, before);
        let mut w: Byml = small();
        w.root.get_mut("Data").unwrap().get_mut("Bool").unwrap().as_arr_mut().unwrap().push(bool_row(h, -1, 0));
        assert!(register(&mut w, &[FLAG]).is_err());
        assert!(!has(&w, FLAG));
    }

    #[test]
    fn a_wide_key_with_the_same_number_is_not_a_clash() {
        let mut z: Byml = small();
        assert_eq!(register(&mut z, &["Ootrr_Wide"]).unwrap(), 1);
    }

    #[test]
    fn the_edited_list_writes_and_reads_back() {
        let mut y: Byml = small();
        register(&mut y, &[FLAG]).unwrap();
        let back: Byml = Byml::parse(&y.write().unwrap()).unwrap();
        assert_eq!(back.root, y.root);
    }

    #[test]
    fn names_are_unique_per_kind_map_and_placed_actor_and_keep_the_prefix() {
        let a: String = name("Gems", "ForestTemple", 0x1234);
        assert_eq!(a, "Ootrr_Gems_ForestTemple_0000000000001234");
        assert_ne!(a, name("Gems", "ForestTemple", 0x1235));
        assert_ne!(a, name("Gate", "ForestTemple", 0x1234));
        assert_ne!(hash(&a), hash(&name("Gems", "FireTemple", 0x1234)));
    }

    fn shape(a: &Ainb, i: usize) -> Vec<String> {
        let all: String = show(a);
        let from: usize = all.find(&format!("element {i} type")).unwrap();
        let body: &str = &all[from..];
        let end: usize = body.find(&format!("\nelement {} type", i + 1)).unwrap_or(body.len());
        body[..end].lines().skip(1).filter(|l| !l.contains("plug ")).map(|l| l.split(" = ").next().unwrap_or(l).split(" from ").next().unwrap_or(l).to_string()).collect()
    }

    const ROOM: &str = "Logic/FireTemple_Level_Room_15_Prefab_e334.logic.module.ainb";
    const ROOM_FLAG: &str = "Gimmick_DefeatEnemy_Open_FireTemple_02";

    #[test]
    fn the_logic_graph_nodes_have_the_shapes_and_roles_of_a_dungeon_rooms_own_defeat_enemy_flag() {
        let Some(root) = real() else {
            return;
        };
        let rf: Romfs = Romfs::open(&root).unwrap();
        let room: Ainb = Ainb::parse(&rf.read(ROOM).unwrap()).unwrap();
        let theirs_set: usize = room.find_els(LOGIC_SET).into_iter().find(|&i| room.in_str(i, LOGIC_NAME) == Some(ROOM_FLAG)).unwrap();
        let theirs_get: usize = room.find_els(LOGIC_GET).into_iter().find(|&i| room.in_str(i, LOGIC_NAME) == Some(ROOM_FLAG)).unwrap();
        let drive: crate::ainb::Input = room.input(BOOL, room.find_in(theirs_set, BOOL, DRIVE).unwrap()).unwrap();
        assert!(drive.src >= 0);
        let mut a: Ainb = Ainb::parse(&rf.read(SOURCE).unwrap()).unwrap();
        let g: usize = logic_get(&mut a, FLAG, "test get").unwrap();
        let s: usize = logic_set(&mut a, FLAG, "test set", g, 0).unwrap();
        let back: Ainb = Ainb::parse(&a.write().unwrap()).unwrap();
        assert_eq!(shape(&back, g), shape(&room, theirs_get));
        assert_eq!(shape(&back, s), shape(&room, theirs_set));
        assert_eq!(back.role(g), room.role(theirs_get));
        assert_eq!(back.role(s), room.role(theirs_set));
        assert_eq!(back.in_str(g, LOGIC_NAME), Some(FLAG));
        assert_eq!(back.in_str(s, LOGIC_NAME), Some(FLAG));
        let x: crate::ainb::Input = back.input(BOOL, back.find_in(s, BOOL, DRIVE).unwrap()).unwrap();
        assert_eq!((x.src, x.plug), (g as i16, 0));
        assert!(crate::ainb::audit(&back).is_empty());
    }

    #[test]
    fn the_games_own_room_flags_are_saved_bools_of_the_same_row_shape_as_ours() {
        let Some(root) = real() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let orig: Byml = Byml::parse(&rf.read_zs(LIST).unwrap()).unwrap();
        let ours: Byml = Byml::parse(&register_list(&rf.read_zs(LIST).unwrap(), &[FLAG]).unwrap()).unwrap();
        let row = |y: &Byml, n: &str| -> Node { bools(y).iter().find(|b| b.get("Hash").and_then(num) == Some(hash(n))).unwrap().clone() };
        for theirs in [ROOM_FLAG, "SpiritTemple_Room06_Unlocked", "BottomOfTheWell_Level_Room_03_Get_SmallKey"] {
            let mut t: Node = row(&orig, theirs);
            t.set("Hash", Node::U32(hash(FLAG)));
            assert_eq!(t, row(&ours, FLAG), "{theirs}");
        }
    }

    pub(super) fn real() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Some(p)
        } else {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            None
        }
    }

    #[test]
    fn the_real_list_gains_one_bool_and_eight_bytes_in_each_size_and_nothing_else() {
        let Some(root) = real() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let raw: Vec<u8> = rf.read_zs(LIST).unwrap();
        let orig: Byml = Byml::parse(&raw).unwrap();
        assert_eq!(orig.write().unwrap(), raw);
        assert!(!has(&orig, FLAG));
        let out: Vec<u8> = register_list(&raw, &[FLAG]).unwrap();
        let y: Byml = Byml::parse(&out).unwrap();
        assert!(has(&y, FLAG));
        let (a, b): (&[Node], &[Node]) = (bools(&orig), bools(&y));
        assert_eq!(b.len(), a.len() + 1);
        assert_eq!(&b[..a.len()], a);
        assert_eq!(b[a.len()], saved_row(FLAG));
        let (Node::Map(ka), Node::Map(kb)) = (orig.root.get("Data").unwrap(), y.root.get("Data").unwrap()) else {
            panic!();
        };
        for ((n, va), (m, vb)) in ka.iter().zip(kb.iter()) {
            assert_eq!(n, m);
            if n != "Bool" {
                assert_eq!(va, vb, "{n}");
            }
        }
        for k in ["AllDataSaveOffset", "AllDataSaveSize"] {
            assert_eq!(meta(&y, k)[0], meta(&orig, k)[0] + ROW_BYTES as i32, "{k}");
        }
        for k in ["SaveDataSize", "SaveDataOffsetPos"] {
            let (p, q): (Vec<i32>, Vec<i32>) = (meta(&orig, k), meta(&y, k));
            assert_eq!(q[0], p[0] + ROW_BYTES as i32, "{k}");
            assert_eq!(&q[1..], &p[1..], "{k}");
        }
        for k in ["FormatVersion", "SaveDirectory", "SaveTypeHash"] {
            assert_eq!(y.root.get("MetaData").unwrap().get(k), orig.root.get("MetaData").unwrap().get(k), "{k}");
        }
        assert_eq!(register_list(&out, &[FLAG]).unwrap(), out);
    }

    #[test]
    fn the_graph_nodes_have_the_shapes_of_the_games_own_and_name_the_flag() {
        let Some(root) = real() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let es: Vec<SEntry> = sarc::parse(&rf.read_zs(crate::difficulty::fairy::GLOBAL).unwrap()).unwrap();
        let mut a: Ainb = Ainb::parse(&sarc::get(&es, "AI/EnemyBase.utility.root.ainb").unwrap().data).unwrap();
        let n: usize = a.els.len();
        let g: usize = read(&mut a, FLAG, "saved flag get").unwrap();
        let s: usize = write(&mut a, FLAG, "saved flag set", true).unwrap();
        assert!(g >= n && s >= n && g != s);
        assert_eq!(a.in_str(g, "GameDataFullName"), Some(FLAG));
        assert_eq!(a.in_str(s, "GameDataFullName"), Some(FLAG));
        let back: Ainb = Ainb::parse(&a.write().unwrap()).unwrap();
        assert_eq!(back.in_str(g, "GameDataFullName"), Some(FLAG));
        assert_eq!(back.in_str(s, "GameDataFullName"), Some(FLAG));
        let away: Ainb = Ainb::parse(&sarc::get(&es, "AI/NpcCommon.IsLookAway.module.ainb").unwrap().data).unwrap();
        assert_eq!(shape(&a, g), shape(&away, away.find_els(GET)[0]));
        let stone: Vec<SEntry> = sarc::parse(&rf.read_zs("Pack/Actor/AgonyStoneReactArea.pack.zs").unwrap()).unwrap();
        let area: Ainb = Ainb::parse(&sarc::get(&stone, "AI/AgonyStoneReactArea.root.ainb").unwrap().data).unwrap();
        assert_eq!(shape(&a, s), shape(&area, area.find_els(PUT)[0]));
    }
}
