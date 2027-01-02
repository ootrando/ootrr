use std::collections::BTreeMap as BM;

use crate::difficulty::Opts;
use crate::enemy_insanity::pick::counts;
use crate::enemy_rando::data::{data, Data as Ed, Kind as Ek};
use crate::enemy_rando::plan::Pick;
use crate::enemy_rando::swap_plando::{parse_all, Entry};
use crate::error::Res;
use crate::pickup_pack::fall::dropped;
use crate::pot_slice::apply::flags;
use crate::pot_slice::data::Kind;
use crate::pot_slice::pickup::TOKEN;
use crate::pot_slice::targets::Give;
use crate::settings::seed::SeedFile;
use crate::slice::key_spots::{pick, Pick as Sp};
use crate::slice::seed_packs::{Kind as Pk, Want};

const GROUND: &str = "Item_Token_Gold";

#[derive(Debug, Clone, PartialEq)]
pub struct Pot {
    pub give: Give,
    pub flag: String,
}

pub fn route(o: &Opts, seed: &SeedFile, ts: &[Give]) -> Res<(Vec<Pot>, Vec<Give>)> {
    let forced: Vec<Entry> = parse_all(&seed.enemies)?;
    if !o.respawn || !ts.iter().any(|t| t.kind == Kind::Flying) || (!o.mix.on() && forced.is_empty()) {
        return Ok((Vec::new(), ts.to_vec()));
    }
    Ok(split(ts, &crate::difficulty::picks(o, &seed.seed, &forced)?, data()?))
}

pub fn split(ts: &[Give], picks: &[Pick], ed: &Ed) -> (Vec<Pot>, Vec<Give>) {
    let named: BM<&str, String> = flags(ts);
    let mut pots: Vec<Pot> = Vec::new();
    let mut rest: Vec<Give> = Vec::new();
    for t in ts {
        let to: Option<&Ek> = picks.iter().find(|p| t.kind == Kind::Flying && p.hash == t.hash && p.from != p.to).and_then(|p| ed.kind(&p.to));
        match (to.filter(|k| counts(k)), named.get(t.name.as_str())) {
            (Some(_), Some(f)) => pots.push(Pot { give: standing(t), flag: f.clone() }),
            _ => rest.push(t.clone()),
        }
    }
    (pots, rest)
}

fn standing(t: &Give) -> Give {
    let ground: Option<Sp> = pick(GROUND).filter(|_| t.actor == dropped(TOKEN));
    Give { actor: ground.map_or_else(|| t.actor.clone(), |p| p.pack), ..t.clone() }
}

pub fn wants(pots: &[Pot]) -> Option<Want> {
    let p: Sp = pick(GROUND)?;
    let spots: Vec<String> = pots.iter().filter(|t| t.give.actor == p.pack).map(|t| t.give.name.clone()).collect();
    (!spots.is_empty()).then(|| Want { name: p.pack.clone(), pick: p, kind: Pk::Holder, spots, named: false })
}

#[cfg(test)]
mod tests {
    use std::path::{Path as P, PathBuf as PB};

    use super::*;
    use crate::ainb::{Ainb, Input};
    use crate::byml::{Byml, Node};
    use crate::enemy_insanity::give::{apply, dead_of, node_named, stage, tell_hash, Plan, LIFT, NO_DROP};
    use crate::pickup_persist::Extra;
    use crate::placement::hash_of;
    use crate::pot_slice::pickup::PICKUPS;
    use crate::pot_slice::targets::targets;
    use crate::pot_slice::twin::logic::{wired, Member, BOOL, CREATE};
    use crate::pot_slice::twin::place::{before, GROUPS, PRESENCE, ROOM};
    use crate::pot_slice::twin::{flag_of, pick_hash, steer::file_of};
    use crate::romfs::Romfs;
    use crate::settings::Settings;
    use crate::slice::data::{Data, State};
    use crate::slice::edit::Edited;
    use crate::staging::Out;

    const BACK: &str = "Enemy_Stalfos";
    const SPLITS: &str = "Enemy_Floormaster";

    fn real() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return None;
        }
        Some(p)
    }

    fn pots(d: &Data) -> Vec<String> {
        let mut v: Vec<String> = d.pots.state.iter().filter(|(n, s)| **s == State::Eligible && d.pots.kind_of(n) == Some(Kind::Flying)).map(|(n, _)| n.clone()).collect();
        v.sort();
        v
    }

    fn gives(d: &Data, pairs: &[(String, String)]) -> Vec<Give> {
        let m: BM<String, String> = pairs.iter().cloned().collect();
        targets(d, &SeedFile::new("s", &Settings::default(), "g", m).unwrap()).unwrap()
    }

    fn all(d: &Data, item: &str) -> Vec<Give> {
        gives(d, &pots(d).into_iter().map(|n| (n, item.to_string())).collect::<Vec<(String, String)>>())
    }

    fn swaps(ts: &[Give], ed: &Ed, to: &str) -> Vec<Pick> {
        ts.iter()
            .map(|t| {
                let p: &crate::enemy_rando::data::Placement = ed.placements.iter().find(|p| p.hash == Some(t.hash)).unwrap_or_else(|| panic!("{} is no enemy placement", t.name));
                Pick { id: p.id.clone(), map: p.map.clone(), hash: t.hash, from: p.kind.clone(), to: to.to_string() }
            })
            .collect()
    }

    fn list(y: &Byml) -> &[Node] {
        y.root.get("Actors").and_then(|a| a.as_arr()).unwrap()
    }

    fn at(y: &Byml, h: u64) -> Option<&Node> {
        let hits: Vec<&Node> = list(y).iter().filter(|a| hash_of(a) == Some(h)).collect();
        assert!(hits.len() < 2, "{h:016x} stands twice");
        hits.first().copied()
    }

    fn named_by(y: &Byml, h: u64) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        for g in y.root.get(GROUPS).and_then(|a| a.as_arr()).unwrap() {
            for r in g.get("References").and_then(|a| a.as_arr()).unwrap_or(&[]) {
                if r.get("Reference") == Some(&Node::U64(h)) {
                    out.push((g.get("Logic").and_then(|v| v.as_str()).unwrap().to_string(), r.get("Id").and_then(|v| v.as_str()).unwrap().to_string()));
                }
            }
        }
        out
    }

    #[test]
    fn bug_a_flying_pot_swapped_to_an_enemy_that_returns_dropped_its_item_on_every_kill() {
        let Some(root) = real() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let d: Data = Data::load().unwrap();
        let ed: &Ed = data().unwrap();
        let ts: Vec<Give> = all(&d, "Rupees (20)");
        let (routed, rest): (Vec<Pot>, Vec<Give>) = split(&ts, &swaps(&ts, ed, BACK), ed);
        assert!(routed.len() >= 20 && rest.is_empty(), "{} {}", routed.len(), rest.len());
        let mut edits: Vec<Edited> = Vec::new();
        let plan: Plan = apply(&mut rf, &[], &routed, &mut edits, &Extra::default()).unwrap();
        let mut outs: Vec<Out> = Vec::new();
        stage(&mut rf, P::new("unused"), &mut outs, &plan).unwrap();
        assert_eq!(plan.spots.len(), routed.len());
        assert_eq!(plan.picks().len(), routed.len());
        for s in &plan.spots {
            let y: Byml = Byml::parse(&edits.iter().find(|e| e.file == s.file).unwrap().bytes).unwrap();
            let foe: &Node = at(&y, s.hash).unwrap();
            let held = |k: &str| foe.get("Dynamic").and_then(|x| x.get(k)).and_then(|x| x.as_str());
            assert_eq!((held("Drop__DropActor"), held("Drop__DropTable")), (None, Some(NO_DROP)), "{} still drops", s.loc);
            assert_eq!(foe.get(PRESENCE), None, "{} keeps coming back", s.loc);
            assert_eq!((s.pick, Some(&s.flag)), (pick_hash(s.hash), flag_of([s.hash].into_iter()).as_ref()));
            let pk: &Node = at(&y, s.pick).unwrap();
            assert_eq!((pk.get("Gyaml").and_then(|v| v.as_str()), pk.get(PRESENCE)), (Some("Obj_Rupee_Red"), Some(&before(&s.flag))), "{}", s.loc);
            assert_eq!(pk.get("Dynamic").and_then(|x| x.get(ROOM)), foe.get("Dynamic").and_then(|x| x.get(ROOM)), "{}", s.loc);
            let (a, b): ([f32; 3], [f32; 3]) = (crate::difficulty::ambush::vec3(foe, "Translate").unwrap(), crate::difficulty::ambush::vec3(pk, "Translate").unwrap());
            assert!((a[0] - b[0]).abs() < 0.01 && (a[1] + LIFT - b[1]).abs() < 0.01 && (a[2] - b[2]).abs() < 0.01, "{} {a:?} {b:?}", s.loc);
            assert!(!s.tell && !s.scene && at(&y, tell_hash(s.hash)).is_none(), "{}", s.loc);
            let (foes, picks): (Vec<(String, String)>, Vec<(String, String)>) = (named_by(&y, s.hash), named_by(&y, s.pick));
            assert!(foes.len() == 1 && picks.len() == 1 && foes[0].0 == picks[0].0, "{} {foes:?} {picks:?}", s.loc);
            let g: Ainb = Ainb::parse(&outs.iter().find(|o| Some(&o.path) == file_of(&foes[0].0).as_ref()).unwrap().z).unwrap();
            assert!(wired(&g).contains(&Member { id: foes[0].1.clone(), pick: picks[0].1.clone(), flag: s.flag.clone() }), "{}", s.loc);
            let (e, p): (usize, usize) = (node_named(&g, &foes[0].1).unwrap(), node_named(&g, &picks[0].1).unwrap());
            let made: Input = g.input(BOOL, g.find_in(p, BOOL, CREATE).unwrap()).unwrap();
            assert_eq!((made.src as usize, Some(made.plug)), (e, dead_of(&g, e)), "{}", s.loc);
            let gone: Input = g.input(BOOL, g.find_in(e, BOOL, "Logic_Delete").unwrap()).unwrap();
            eprintln!("{} owned {} moved {} removed by its room {}", s.loc, s.owned, s.moved, gone.src != -1);
            assert_eq!(gone.src, -1, "{}: a cleared room removes the enemy before its item is taken", s.loc);
        }
    }

    #[test]
    fn bug_every_pickup_a_swapped_flying_pot_can_hold_is_given_once_and_the_token_too() {
        let Some(root) = real() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let d: Data = Data::load().unwrap();
        let ed: &Ed = data().unwrap();
        let spot: String = pots(&d)[0].clone();
        for (item, hung) in PICKUPS {
            let ts: Vec<Give> = gives(&d, &[(spot.clone(), item.to_string())]);
            let (routed, _): (Vec<Pot>, Vec<Give>) = split(&ts, &swaps(&ts, ed, BACK), ed);
            let made: BM<String, Want> = wants(&routed).into_iter().map(|w| (w.name.clone(), w)).collect();
            assert_eq!(made.is_empty(), hung != TOKEN, "{item}");
            let extra: Extra = if made.is_empty() { Extra::default() } else { crate::slice::seed_packs::pool(&root, crate::modpack::Host::Longshot, &made).unwrap() };
            let mut edits: Vec<Edited> = Vec::new();
            let plan: Plan = apply(&mut rf, &[], &routed, &mut edits, &extra).unwrap_or_else(|e| panic!("{item}: {e}"));
            let y: Byml = Byml::parse(&edits.iter().find(|e| e.file == plan.spots[0].file).unwrap().bytes).unwrap();
            let shown: &str = if hung == TOKEN { "Obj_Token_GoldLand" } else { ts[0].actor.as_str() };
            assert_eq!(at(&y, plan.spots[0].pick).unwrap().get("Gyaml").and_then(|v| v.as_str()), Some(shown), "{item}");
            assert!(at(&y, ts[0].hash).unwrap().get("Dynamic").and_then(|x| x.get("Drop__DropActor")).is_none(), "{item}");
        }
    }

    #[test]
    fn bug_a_flying_pot_that_is_not_swapped_keeps_holding_its_item_itself() {
        let d: Data = Data::load().unwrap();
        let ed: &Ed = data().unwrap();
        let ts: Vec<Give> = all(&d, "Rupees (20)");
        let mut same: Vec<Pick> = swaps(&ts, ed, BACK);
        for p in same.iter_mut() {
            p.to = p.from.clone();
        }
        assert_eq!(split(&ts, &[], ed), (Vec::new(), ts.clone()));
        assert_eq!(split(&ts, &same, ed), (Vec::new(), ts.clone()));
        let one: Vec<Pick> = swaps(&ts[..1], ed, BACK);
        let (routed, rest): (Vec<Pot>, Vec<Give>) = split(&ts, &one, ed);
        assert_eq!((routed.len(), &routed[0].give, rest.as_slice()), (1, &ts[0], &ts[1..]));
        let plain: String = d.pots.state.iter().find(|(n, s)| **s == State::Eligible && d.pots.kind_of(n) == Some(Kind::Pot)).map(|(n, _)| n.clone()).unwrap();
        let other: Vec<Give> = gives(&d, &[(plain, "Rupees (20)".to_string())]);
        let odd: Vec<Pick> = vec![Pick { hash: other[0].hash, ..one[0].clone() }];
        assert_eq!(split(&other, &odd, ed), (Vec::new(), other.clone()));
    }

    #[test]
    fn bug_only_a_build_whose_enemies_always_return_takes_the_item_out_of_a_swapped_flying_pot() {
        let d: Data = Data::load().unwrap();
        let ts: Vec<Give> = all(&d, "Rupees (20)");
        let mut seed: SeedFile = SeedFile::new("s", &Settings::default(), "g", BM::new()).unwrap();
        let back: Opts = Opts { respawn: true, ..Opts::default() };
        assert_eq!(route(&back, &seed, &ts).unwrap(), (Vec::new(), ts.clone()), "nothing is swapped");
        seed.enemies = vec![format!("SpiritTemple:{:016x}={BACK}", 10240421721149013838u64)];
        let (routed, rest): (Vec<Pot>, Vec<Give>) = route(&back, &seed, &ts).unwrap();
        assert_eq!((routed.len(), routed[0].give.hash, rest.len()), (1, 10240421721149013838, ts.len() - 1));
        assert_eq!(route(&Opts::default(), &seed, &ts).unwrap(), (Vec::new(), ts.clone()), "its permanent row already gives the item once");
        let random: Opts = Opts { mix: crate::enemy_rando::swap_mix::Mix::PureRandom, ..Opts::default() };
        assert_eq!(route(&random, &seed, &ts).unwrap(), (Vec::new(), ts.clone()));
    }

    #[test]
    fn a_kind_whose_death_is_not_proven_to_reveal_an_item_keeps_holding_it_itself() {
        let d: Data = Data::load().unwrap();
        let ed: &Ed = data().unwrap();
        let ts: Vec<Give> = all(&d, "Rupees (20)");
        let unproven: Vec<&str> = ed.placeable().into_iter().filter(|k| !counts(k)).map(|k| k.id.as_str()).collect();
        assert!(unproven.contains(&SPLITS), "{unproven:?}");
        eprintln!("{} kinds keep the item themselves: {unproven:?}", unproven.len());
        for k in ed.placeable() {
            let (routed, rest): (Vec<Pot>, Vec<Give>) = split(&ts, &swaps(&ts, ed, &k.id), ed);
            assert_eq!((routed.len(), rest.len()), if counts(k) { (ts.len(), 0) } else { (0, ts.len()) }, "{}", k.id);
        }
    }
}
