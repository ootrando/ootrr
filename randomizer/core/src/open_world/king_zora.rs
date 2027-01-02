use std::path::Path as P;

use crate::ainb::Ainb;
use crate::byml::{Byml, Node};
use crate::error::{Error, Res};
use crate::qol::edit_plain;
use crate::romfs::Romfs;
use crate::sarc::{get, parse, set, write, Entry};
use crate::staging::{with_staged, Out};
use crate::story_skip::stage_late_file;

pub const SCHEDULE_PACK: &str = crate::gerudo_card::SCHEDULE_PACK;
pub const STEP01_SCHEDULE: &str = "Component/AIScheduleParam/Get_StoneOfWater_Step01_Npc_Zora_KingZora_child.game__component__AIScheduleParam.bgyml";
pub const STEP07_SCHEDULE: &str = "Component/AIScheduleParam/Get_StoneOfWater_Step07_Npc_Zora_KingZora_child.game__component__AIScheduleParam.bgyml";
pub const DEFAULT_SCHEDULE: &str = "Component/AIScheduleParam/Npc_Zora_KingZora_child.game__component__AIScheduleParam.bgyml";
pub const ACTOR_PACK: &str = "Pack/Actor/Npc_Zora_KingZora_child.pack.zs";
pub const UTILITY_AI: &str = "AI/Npc_Zora_KingZora_child.utility.root.ainb";
pub const MOVED_FLAG: &str = "HavePlayedEvent.Dm_Zora_0010";
pub const OLD_EXP: &str = super::MOVED_EXP;

const STR_KIND: usize = 3;
const CONDS: &str = "ConditionalSchedule";
const DEFAULT: &str = "DefaultSchedule";
const FLAG: &str = "ConditionFlag";
const REVERSE: &str = "IsReverseCondition";

pub fn closed_condition(step01_raw: &[u8]) -> Res<Node> {
    let y: Byml = Byml::parse(step01_raw)?;
    let mut cond: Node = y
        .root
        .get(DEFAULT)
        .cloned()
        .ok_or(Error::Format("king zora: Step01 schedule has no DefaultSchedule, the game files differ"))?;
    cond.set(FLAG, Node::Str(MOVED_FLAG.to_string()));
    cond.set(REVERSE, Node::Bool(true));
    Ok(cond)
}

pub fn gate_schedule(raw: &[u8], cond: &Node) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let list: &mut Vec<Node> = y
        .root
        .get_mut(CONDS)
        .and_then(|c| c.as_arr_mut())
        .ok_or(Error::Format("king zora: schedule has no ConditionalSchedule, the game files differ"))?;
    if list.iter().any(|c| c.get(FLAG).and_then(|v| v.as_str()) == Some(MOVED_FLAG)) {
        return Err(Error::Format("king zora: schedule already gates on Dm_Zora_0010"));
    }
    list.push(cond.clone());
    y.write()
}

fn replace_check_game_data(n: &mut Node, from: &str, to: &str) -> usize {
    match n {
        Node::Map(xs) => {
            let mut hits: usize = 0;
            let mut changed_path: bool = false;
            for (k, v) in xs.iter_mut() {
                if k == "GameDataPath" {
                    if let Node::Str(s) = v {
                        if s == from {
                            *s = to.to_string();
                            hits += 1;
                            changed_path = true;
                        }
                    }
                } else {
                    hits += replace_check_game_data(v, from, to);
                }
            }
            if changed_path {
                for (k, v) in xs.iter_mut() {
                    if k == "IsTrimGameDataPath" {
                        *v = Node::Bool(false);
                    }
                }
            }
            hits
        }
        Node::Arr(xs) => xs.iter_mut().map(|x| replace_check_game_data(x, from, to)).sum(),
        _ => 0,
    }
}

pub fn patch_attention(raw: &[u8]) -> Res<Option<Vec<u8>>> {
    let mut y: Byml = Byml::parse(raw)?;
    let hits: usize = replace_check_game_data(&mut y.root, OLD_EXP, MOVED_FLAG);
    if hits == 0 {
        return Ok(None);
    }
    Ok(Some(y.write()?))
}

fn str_val(a: &Ainb, g: usize) -> Option<&str> {
    let inp: crate::ainb::Input = a.input(STR_KIND, g)?;
    if inp.val.len() != 4 {
        return None;
    }
    let off: u32 = u32::from_le_bytes([inp.val[0], inp.val[1], inp.val[2], inp.val[3]]);
    Some(a.s(off))
}

pub fn patch_utility_ai(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let mut targets: Vec<usize> = Vec::new();
    for g in 0.. {
        let Some(val) = str_val(&a, g) else {
            break;
        };
        if val == OLD_EXP {
            targets.push(g);
        }
    }
    if targets.is_empty() {
        return Err(Error::Format("king zora: utility AI has no Get_StoneOfWater_IsAfter_Step06_Exp input, the game files differ"));
    }
    let off: u32 = a.pool.add(MOVED_FLAG);
    let bytes: [u8; 4] = off.to_le_bytes();
    for g in targets {
        a.set_in_val(STR_KIND, g, &bytes)?;
    }
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back != a {
        return Err(Error::Format("king zora: edited utility AI does not parse back"));
    }
    Ok(out)
}

pub fn patch_schedule_pack(raw: &[u8]) -> Res<(Vec<u8>, Node)> {
    let mut es: Vec<Entry> = parse(raw)?;
    let step01: &Entry = get(&es, STEP01_SCHEDULE)
        .ok_or(Error::Format("king zora: schedule pack has no Step01 schedule, the game files differ"))?;
    let cond: Node = closed_condition(&step01.data)?;
    let step07: &Entry = get(&es, STEP07_SCHEDULE)
        .ok_or(Error::Format("king zora: schedule pack has no Step07 schedule, the game files differ"))?;
    let patched: Vec<u8> = gate_schedule(&step07.data, &cond)?;
    set(&mut es, STEP07_SCHEDULE, patched);
    Ok((write(&es)?, cond))
}

pub fn patch_actor_pack(raw: &[u8]) -> Res<Vec<u8>> {
    let mut es: Vec<Entry> = parse(raw)?;
    let ai: &Entry = get(&es, UTILITY_AI)
        .ok_or(Error::Format("king zora: actor pack has no utility AI, the game files differ"))?;
    let patched_ai: Vec<u8> = patch_utility_ai(&ai.data)?;
    set(&mut es, UTILITY_AI, patched_ai);

    let mut attn_names: Vec<String> = Vec::new();
    for e in &es {
        if e.name.starts_with("Attention/ClientParam/") && e.name.ends_with(".bgyml") {
            attn_names.push(e.name.clone());
        }
    }
    let mut attn_hits: usize = 0;
    for name in attn_names {
        let data: Vec<u8> = get(&es, &name)
            .ok_or(Error::Format("king zora: attention entry disappeared"))?
            .data
            .clone();
        if let Some(out) = patch_attention(&data)? {
            set(&mut es, &name, out);
            attn_hits += 1;
        }
    }
    if attn_hits == 0 {
        return Err(Error::Format("king zora: actor pack has no attention ClientParam with Get_StoneOfWater_IsAfter_Step06_Exp, the game files differ"));
    }
    write(&es)
}

pub fn stage_late(rf: &mut Romfs, late: &mut Vec<Out>, work: &P) -> Res<()> {
    let mut cond_slot: Option<Node> = None;
    stage_late_file(rf, late, work, SCHEDULE_PACK, |raw| {
        let (out, cond): (Vec<u8>, Node) = patch_schedule_pack(raw)?;
        cond_slot = Some(cond);
        Ok(out)
    })?;
    let cond: Node = cond_slot.ok_or(Error::Format("king zora: schedule pack did not produce closed condition"))?;
    let loose: Out = with_staged(work, |have| edit_plain(rf, have, DEFAULT_SCHEDULE, |raw| gate_schedule(raw, &cond)))?;
    if let Some(slot) = late.iter_mut().find(|o| o.path == DEFAULT_SCHEDULE) {
        *slot = loose;
    } else {
        late.push(loose);
    }
    stage_late_file(rf, late, work, ACTOR_PACK, patch_actor_pack)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf as PB;

    fn real() -> Option<Romfs> {
        let p: PB = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Some(Romfs::open(&p).unwrap())
        } else {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            None
        }
    }

    fn has_str(n: &Node, needle: &str) -> bool {
        match n {
            Node::Str(s) => s == needle,
            Node::Arr(xs) => xs.iter().any(|x| has_str(x, needle)),
            Node::Map(xs) => xs.iter().any(|(_, v)| has_str(v, needle)),
            _ => false,
        }
    }

    #[test]
    fn bug_king_zora_stays_blocking_until_dm_zora_0010_even_after_step07() {
        let Some(mut rf) = real() else {
            return;
        };
        let pack_raw: Vec<u8> = rf.read_zs(SCHEDULE_PACK).unwrap();
        let (patched_pack, cond): (Vec<u8>, Node) = patch_schedule_pack(&pack_raw).unwrap();
        let es: Vec<Entry> = parse(&patched_pack).unwrap();
        let step07: Byml = Byml::parse(&get(&es, STEP07_SCHEDULE).unwrap().data).unwrap();
        let list: &[Node] = step07.root.get(CONDS).unwrap().as_arr().unwrap();
        let last: &Node = list.last().unwrap();
        assert_eq!(last.get(FLAG).and_then(|v| v.as_str()), Some(MOVED_FLAG));
        assert_eq!(last.get(REVERSE), Some(&Node::Bool(true)));
        let action: &Node = &last.get("ActionSchedule").unwrap().as_arr().unwrap()[0];
        assert!(action.get("ActionType").is_none());

        let def_raw: Vec<u8> = rf.read(DEFAULT_SCHEDULE).unwrap();
        let patched_def: Vec<u8> = gate_schedule(&def_raw, &cond).unwrap();
        let def: Byml = Byml::parse(&patched_def).unwrap();
        let dlast: &Node = def.root.get(CONDS).unwrap().as_arr().unwrap().last().unwrap();
        assert_eq!(dlast.get(FLAG).and_then(|v| v.as_str()), Some(MOVED_FLAG));
        assert_eq!(dlast.get(REVERSE), Some(&Node::Bool(true)));

        let actor_raw: Vec<u8> = rf.read_zs(ACTOR_PACK).unwrap();
        let patched_actor: Vec<u8> = patch_actor_pack(&actor_raw).unwrap();
        let aes: Vec<Entry> = parse(&patched_actor).unwrap();

        let mut moved_attn: usize = 0;
        for e in &aes {
            if e.name.starts_with("Attention/ClientParam/") && e.name.ends_with(".bgyml") {
                let y: Byml = Byml::parse(&e.data).unwrap();
                assert!(!has_str(&y.root, OLD_EXP), "{}", e.name);
                if has_str(&y.root, MOVED_FLAG) {
                    let cg: &Node = y.root.get("CheckList").unwrap().as_arr().unwrap()[6].get("CheckGameData").unwrap();
                    assert_eq!(cg.get("IsTrimGameDataPath"), Some(&Node::Bool(false)), "{}", e.name);
                    moved_attn += 1;
                }
            }
        }
        assert_eq!(moved_attn, 7);

        let ai: Ainb = Ainb::parse(&get(&aes, UTILITY_AI).unwrap().data).unwrap();
        let mut saw_moved: bool = false;
        for g in 0.. {
            let Some(val) = str_val(&ai, g) else {
                break;
            };
            assert_ne!(val, OLD_EXP);
            if val == MOVED_FLAG {
                saw_moved = true;
            }
        }
        assert!(saw_moved);
        assert!(patch_schedule_pack(&patched_pack).is_err());
    }
}
