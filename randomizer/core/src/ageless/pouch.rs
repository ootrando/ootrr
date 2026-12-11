use std::path::Path as P;

use crate::ageless::Opts;
use crate::byml::{Byml, Node};
use crate::error::{Error as E, Res};
use crate::pickup_pack::rows::POUCH_INFO;
use crate::romfs::Romfs;
use crate::sarc::{self, Entry};
use crate::staging::{edit_staged, Out};
use crate::story_skip::stage_late_file;

pub const POUCH_TABLE: &str = "UI/Pouch/PouchTable/PouchTable.game__ui__PouchTable.bgyml";
const CHILD_USABLE: &str = "IsUsableChild";
const ADULT_USABLE: &str = "IsUsableAdult";
const CHILD_EQUIP: &str = "ChildEquipment";
const ADULT_EQUIP: &str = "AdultEquipment";
const SUB_TYPE: &str = "WeaponSubType";
const FOR_ADULT: &str = "ForAdult";
const EQUIP_DIR: &str = "GameParameter/PlayerEquipmentActor/";

fn actor_path(a: &str) -> String {
    format!("Work/Actor/{a}.engine__actor__ActorParam.gyml")
}

fn s(x: &str) -> Node {
    Node::Str(x.to_string())
}

fn enable_usable(root: &mut Node, array: &str, actor: &str, child: bool, adult: bool) -> Res<usize> {
    let list: &mut Vec<Node> = root
        .get_mut(array)
        .and_then(|v| v.as_arr_mut())
        .ok_or_else(|| E::Msg(format!("ageless: PouchTable lacks {array}")))?;
    let mut n: usize = 0;
    for slot in list.iter_mut() {
        let Some(actors) = slot.get_mut("Actor").and_then(|v| v.as_arr_mut()) else {
            continue;
        };
        for a in actors.iter_mut() {
            if a.get("ActorShort").and_then(|v| v.as_str()) == Some(actor) {
                if child {
                    a.set(CHILD_USABLE, Node::Bool(true));
                }
                if adult {
                    a.set(ADULT_USABLE, Node::Bool(true));
                }
                n += 1;
            }
        }
    }
    Ok(n)
}

pub fn patch_pouch_table(raw: &[u8], o: &Opts) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let rules: [(bool, &str, &str, bool, bool); 22] = [
        (o.kokiri_sword, "EquipmentArray", "Weapon_Sword_Kokiri", false, true),
        (o.master_sword, "EquipmentArray", "Weapon_Sword_Master", true, false),
        (o.giants_knife, "EquipmentArray", "Weapon_Sword_Giant", true, false),
        (o.giants_knife, "EquipmentArray", "Weapon_Sword_BrokenGiant", true, false),
        (o.biggoron_sword, "EquipmentArray", "Weapon_Sword_Biggoron", true, false),
        (o.deku_shield, "EquipmentArray", "Weapon_Shield_Deku", false, true),
        (o.sticks, "ItemArray", "Item_DekuStick", false, true),
        (o.boomerang, "ItemArray", "Item_Boomerang", false, true),
        (o.hammer, "ItemArray", "Item_Hammer", true, false),
        (o.hookshot, "ItemArray", "Item_Hookshot", true, false),
        (o.hookshot, "ItemArray", "Item_Longshot", true, false),
        (o.slingshot, "ItemArray", "Weapon_Range_SlingShot", false, true),
        (o.slingshot, "NoDisplayArray", "Item_DekuSeed", false, true),
        (o.bow, "ItemArray", "Item_Arrow_Normal", true, false),
        (o.bow, "ItemArray", "Weapon_Range_Bow", true, false),
        (o.bow, "ItemArray", "Item_Arrow_Fire", true, false),
        (o.bow, "ItemArray", "Pouch_Range_BowAndArrow_Fire", true, false),
        (o.bow, "ItemArray", "Item_Arrow_Ice", true, false),
        (o.bow, "ItemArray", "Pouch_Range_BowAndArrow_Ice", true, false),
        (o.bow, "ItemArray", "Item_Arrow_Light", true, false),
        (o.bow, "ItemArray", "Pouch_Range_BowAndArrow_Light", true, false),
        (o.strength, "CollectArray", "Armor_Adult_Gauntlet_Silver", true, false),
    ];
    for (on, arr, actor, child, adult) in rules {
        if on {
            let n: usize = enable_usable(&mut y.root, arr, actor, child, adult)?;
            if n == 0 {
                return Err(E::Msg(format!("ageless: PouchTable {arr} has no {actor}")));
            }
        }
    }
    if o.strength {
        for (actor, child, adult) in [("Armor_Adult_Gauntlet_Gold", true, false), ("Armor_Child_Gauntlet_Goron", false, true)] {
            let n: usize = enable_usable(&mut y.root, "CollectArray", actor, child, adult)?;
            if n == 0 {
                return Err(E::Msg(format!("ageless: PouchTable CollectArray has no {actor}")));
            }
        }
    }
    y.write()
}

fn strip_for_adult(v: &str) -> Option<String> {
    let parts: Vec<&str> = v.split(',').filter(|p| *p != FOR_ADULT).collect();
    if parts.len() == v.split(',').count() {
        return None;
    }
    Some(parts.join(","))
}

pub fn patch_pouch_info(raw: &[u8], o: &Opts) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let rows: &mut Vec<Node> = y
        .root
        .as_arr_mut()
        .ok_or(E::Format("ageless: PouchActorInfo is not a row list"))?;
    for r in rows.iter_mut() {
        let Some(id) = r.get("__RowId").and_then(|v| v.as_str()).map(|x| x.to_string()) else {
            continue;
        };
        match id.as_str() {
            "Item_Sword_Kokiri" if o.kokiri_sword => {
                r.set(ADULT_EQUIP, s(&actor_path("Weapon_Sword_Kokiri")));
            }
            "Item_Sword_Master" if o.master_sword => {
                r.set(CHILD_EQUIP, s(&actor_path("Weapon_Sword_Master")));
            }
            "Item_Gauntlet_Silver" | "Armor_Adult_Gauntlet_Silver" | "Pouch_Gauntlet_Silver" if o.strength => {
                r.set(CHILD_EQUIP, s(&actor_path("Armor_Adult_Gauntlet_Silver")));
            }
            "Item_Gauntlet_Gold" | "Armor_Adult_Gauntlet_Gold" if o.strength => {
                r.set(CHILD_EQUIP, s(&actor_path("Armor_Adult_Gauntlet_Gold")));
            }
            "Pouch_Gauntlet_Gold" if o.strength => {
                r.set(ADULT_EQUIP, s(&actor_path("Armor_Adult_Gauntlet_Gold")));
                r.set(CHILD_EQUIP, s(&actor_path("Armor_Adult_Gauntlet_Gold")));
                r.set("LiftableGrade", s("High"));
            }
            _ => {}
        }
        let strip: bool = (id == "Weapon_Shield_Hylian" && o.hylian_shield)
            || (id == "Weapon_Sword_Biggoron" && o.biggoron_sword)
            || ((id == "Weapon_Sword_Giant" || id == "Weapon_Sword_BrokenGiant") && o.giants_knife);
        if strip
            && let Some(cur) = r.get(SUB_TYPE).and_then(|v| v.as_str()).map(|x| x.to_string())
            && let Some(next) = strip_for_adult(&cur)
        {
            if next.is_empty() {
                r.remove(SUB_TYPE);
            } else {
                r.set(SUB_TYPE, s(&next));
            }
        }
    }
    y.write()
}

pub fn patch_item_pack(raw: &[u8], key: &str, actor: &str) -> Res<Vec<u8>> {
    let mut es: Vec<Entry> = sarc::parse(raw)?;
    let mut n: usize = 0;
    for e in es.iter_mut().filter(|e| e.name.starts_with(EQUIP_DIR) && e.name.ends_with(".bgyml")) {
        let mut y: Byml = Byml::parse(&e.data)?;
        y.root.set(key, s(&actor_path(actor)));
        e.data = y.write()?;
        n += 1;
    }
    if n == 0 {
        return Err(E::Msg(format!("ageless: item pack for {actor} has no PlayerEquipmentActor")));
    }
    sarc::write(&es)
}

pub fn stage(rf: &mut Romfs, late: &mut Vec<Out>, work: &P, o: &Opts, master_sword_item: bool) -> Res<()> {
    edit_staged(rf, late, work, POUCH_TABLE, false, |b| patch_pouch_table(b, o))?;
    stage_late_file(rf, late, work, POUCH_INFO, |b| patch_pouch_info(b, o))?;
    let packs: [(bool, &str, &str, &str); 9] = [
        (o.kokiri_sword, "Item_Sword_Kokiri", "Adult", "Weapon_Sword_Kokiri"),
        (o.master_sword && master_sword_item, crate::master_sword::item::ACTOR, "Child", "Weapon_Sword_Master"),
        (o.strength, "Item_Gauntlet_Silver", "Child", "Armor_Adult_Gauntlet_Silver"),
        (o.strength, "Item_Gauntlet_Gold", "Child", "Armor_Adult_Gauntlet_Gold"),
        (o.strength, "Armor_Adult_Gauntlet_Silver", "Child", "Armor_Adult_Gauntlet_Silver"),
        (o.strength, "Armor_Adult_Gauntlet_Gold", "Child", "Armor_Adult_Gauntlet_Gold"),
        (o.strength, "Pouch_Gauntlet_Silver", "Child", "Armor_Adult_Gauntlet_Silver"),
        (o.strength, "Pouch_Gauntlet_Gold", "Child", "Armor_Adult_Gauntlet_Gold"),
        (o.strength, "Pouch_Gauntlet_Gold", "Adult", "Armor_Adult_Gauntlet_Gold"),
    ];
    for (on, pack, key, actor) in packs {
        if !on {
            continue;
        }
        let p: String = format!("Pack/Actor/{pack}.pack.zs");
        let staged: bool = late.iter().any(|x| x.path == p) || work.join("Pack").join("Actor").join(format!("{pack}.pack.zs")).is_file();
        if staged || rf.has(&p)? {
            stage_late_file(rf, late, work, &p, |b| patch_item_pack(b, key, actor))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_for_adult_keeps_other_tags() {
        assert_eq!(strip_for_adult("Blunt,ForAdult,HyliaShield,CanEat").as_deref(), Some("Blunt,HyliaShield,CanEat"));
        assert_eq!(strip_for_adult("ForAdult").as_deref(), Some(""));
        assert_eq!(strip_for_adult("Blunt,DekuShield,CanEat"), None);
    }

    #[test]
    fn patch_pouch_table_sets_usable_flags_per_option() {
        let slot = |name: &str, c: bool, a: bool| {
            let mut m: Node = Node::Map(vec![("ActorShort".to_string(), s(name))]);
            if c {
                m.set(CHILD_USABLE, Node::Bool(true));
            }
            if a {
                m.set(ADULT_USABLE, Node::Bool(true));
            }
            Node::Map(vec![("Actor".to_string(), Node::Arr(vec![m]))])
        };
        let y: Byml = Byml {
            root: Node::Map(vec![
                ("CollectArray".to_string(), Node::Arr(vec![slot("Armor_Adult_Gauntlet_Silver", false, true), slot("Armor_Adult_Gauntlet_Gold", false, true), slot("Armor_Child_Gauntlet_Goron", true, false)])),
                ("EquipmentArray".to_string(), Node::Arr(vec![slot("Weapon_Sword_Kokiri", true, false), slot("Weapon_Sword_Master", false, true)])),
                ("ItemArray".to_string(), Node::Arr(vec![slot("Item_Hookshot", false, true), slot("Item_Longshot", false, true)])),
                ("NoDisplayArray".to_string(), Node::Arr(vec![slot("Item_DekuSeed", true, false)])),
            ]),
            version: 7,
            big: false,
        };
        let raw: Vec<u8> = y.write().unwrap();
        let o: Opts = Opts { kokiri_sword: true, hookshot: true, ..Opts::default() };
        let out: Byml = Byml::parse(&patch_pouch_table(&raw, &o).unwrap()).unwrap();
        let kokiri: &Node = &out.root.get("EquipmentArray").unwrap().as_arr().unwrap()[0].get("Actor").unwrap().as_arr().unwrap()[0];
        let master: &Node = &out.root.get("EquipmentArray").unwrap().as_arr().unwrap()[1].get("Actor").unwrap().as_arr().unwrap()[0];
        let hook: &Node = &out.root.get("ItemArray").unwrap().as_arr().unwrap()[0].get("Actor").unwrap().as_arr().unwrap()[0];
        let long: &Node = &out.root.get("ItemArray").unwrap().as_arr().unwrap()[1].get("Actor").unwrap().as_arr().unwrap()[0];
        assert_eq!(kokiri.get(ADULT_USABLE), Some(&Node::Bool(true)));
        assert_eq!(master.get(CHILD_USABLE), None);
        assert_eq!(hook.get(CHILD_USABLE), Some(&Node::Bool(true)));
        assert_eq!(long.get(CHILD_USABLE), Some(&Node::Bool(true)));
    }

    #[test]
    fn real_pouch_table_and_info_patch_cleanly() {
        let Some(root) = ootrr_game::test_romfs::env_os() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(P::new(&root)).unwrap();
        let raw_table: Vec<u8> = rf.read(POUCH_TABLE).unwrap();
        let all_out: Vec<u8> = patch_pouch_table(&raw_table, &Opts::all()).unwrap();
        let y: Byml = Byml::parse(&all_out).unwrap();
        assert!(y.root.get("EquipmentArray").is_some());
        let hook_only: Vec<u8> = patch_pouch_table(&raw_table, &Opts { hookshot: true, ..Opts::default() }).unwrap();
        let yh: Byml = Byml::parse(&hook_only).unwrap();
        let items: &[Node] = yh.root.get("ItemArray").unwrap().as_arr().unwrap();
        let mut hook_ok: bool = false;
        let mut long_ok: bool = false;
        for slot in items {
            for a in slot.get("Actor").and_then(|v| v.as_arr()).unwrap_or(&[]) {
                match a.get("ActorShort").and_then(|v| v.as_str()) {
                    Some("Item_Hookshot") => hook_ok = a.get(CHILD_USABLE) == Some(&Node::Bool(true)),
                    Some("Item_Longshot") => long_ok = a.get(CHILD_USABLE) == Some(&Node::Bool(true)),
                    _ => {}
                }
            }
        }
        assert!(hook_ok && long_ok);
        let raw_info: Vec<u8> = rf.read_zs(POUCH_INFO).unwrap();
        let out_info: Vec<u8> = patch_pouch_info(&raw_info, &Opts::all()).unwrap();
        let yi: Byml = Byml::parse(&out_info).unwrap();
        let rows: &[Node] = yi.root.as_arr().unwrap();
        let gold: &Node = rows.iter().find(|r| r.get("__RowId").and_then(|v| v.as_str()) == Some("Pouch_Gauntlet_Gold")).unwrap();
        assert_eq!(gold.get("LiftableGrade").and_then(|v| v.as_str()), Some("High"));
        assert_eq!(gold.get(CHILD_EQUIP).and_then(|v| v.as_str()), Some(actor_path("Armor_Adult_Gauntlet_Gold").as_str()));
        let hylian: &Node = rows.iter().find(|r| r.get("__RowId").and_then(|v| v.as_str()) == Some("Weapon_Shield_Hylian")).unwrap();
        assert!(!hylian.get(SUB_TYPE).and_then(|v| v.as_str()).unwrap_or("").contains(FOR_ADULT));
        for (pack, actor) in [
            ("Pack/Actor/Armor_Adult_Gauntlet_Silver.pack.zs", "Armor_Adult_Gauntlet_Silver"),
            ("Pack/Actor/Armor_Adult_Gauntlet_Gold.pack.zs", "Armor_Adult_Gauntlet_Gold"),
            ("Pack/Actor/Pouch_Gauntlet_Silver.pack.zs", "Armor_Adult_Gauntlet_Silver"),
            ("Pack/Actor/Pouch_Gauntlet_Gold.pack.zs", "Armor_Adult_Gauntlet_Gold"),
        ] {
            let out: Vec<u8> = patch_item_pack(&rf.read_zs(pack).unwrap(), "Child", actor).unwrap();
            let es: Vec<Entry> = sarc::parse(&out).unwrap();
            let pe: &Entry = es.iter().find(|e| e.name.starts_with(EQUIP_DIR) && e.name.ends_with(".bgyml")).unwrap();
            let py: Byml = Byml::parse(&pe.data).unwrap();
            assert_eq!(py.root.get("Child").and_then(|v| v.as_str()), Some(actor_path(actor).as_str()));
        }
    }
}
