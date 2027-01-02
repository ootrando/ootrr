use super::feints::{counter, timed, IDLE};
use super::projectile::STATE;
use super::steer::s32_le;
use super::*;
use crate::ainb::graft::set_command;
use crate::difficulty::fx::BoneFx;
use crate::difficulty::hook::PARALLEL;

const FIRE_KEY: &str = "OotrrBladeFire";
const LIGHT_KEY: &str = "OotrrBladeLight";

pub(super) const CARD: BehaviorCardDef = BehaviorCardDef {
    id: "weapon_vfx",
    name: "Weapon VFX",
    summary: "Light an enemy's weapon with its own ELink effect during listed attacks and fade it when each attack ends.",
    params: &[
        ParamDef { key: "effect", title: "Weapon effect", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Enm_Fire_Burn_M_00"), tried: Tried::No, choices: &[], note: "Looping effect the enemy already plays, shown once at each offset." },
        ParamDef { key: "light_effect", title: "Light effect", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::No, choices: &[], note: "Optional point light effect the enemy already plays, shown at the middle offset. Leave empty for no light." },
        ParamDef { key: "bone", title: "Weapon bone", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Weapon_R"), tried: Tried::No, choices: &[], note: "Bone of this enemy that holds the effects." },
        ParamDef { key: "offsets_z", title: "Offsets along the weapon", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("0.3,0.5,0.7,0.9"), tried: Tried::No, choices: &[], note: "1 to 8 distances in metres along the bone's Z axis, separated by commas. Each must be a number the game's effect table already stores." },
        ParamDef { key: "stagger", title: "Sweep stagger", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(0), tried: Tried::No, choices: &[], note: "0 to 30 frames between each offset lighting up along the blade. 0 lights every offset at once on enter." },
        ParamDef { key: "commands", title: "Attack commands", unit: Unit::Text, ty: Type::StrList, default: ParamDefault::StrList(&[]), tried: Tried::No, choices: &[], note: "ActionRoot commands that light the weapon. List this card after the cards that add those commands." },
    ],
    heap_extra: 0,
};

fn offsets(text: &str) -> Option<Vec<f32>> {
    let out: Vec<f32> = text.split(',').map(|s| s.trim().parse::<f32>().ok().filter(|v| v.is_finite())).collect::<Option<Vec<f32>>>()?;
    (1..=8).contains(&out.len()).then_some(out)
}

fn parallel_all(a: &mut Ainb, seed: &str, kids: &[usize]) -> Res<usize> {
    let mut spec: Spec = Spec::composite(PARALLEL, seed).prop(0, "EndPolicy", vec![0; 4]).prop(0, "ResultPolicy", vec![0; 4]);
    for &k in kids {
        spec = spec.kid(k, "");
    }
    a.add_node(&spec)
}

fn wrap(a: &mut Ainb, seed: &str, update: usize, keys: &[&str], fire_count: usize, stagger: i32) -> Res<usize> {
    let mut out: Vec<usize> = Vec::new();
    for key in keys {
        out.push(fx::fade(a, &format!("{seed} fade {key}"), key)?);
    }
    let leave: usize = parallel_all(a, &format!("{seed} leave"), &out)?;
    let (enter, body): (usize, usize) = if stagger <= 0 || fire_count <= 1 {
        let mut lit: Vec<usize> = Vec::new();
        for key in keys {
            lit.push(fx::cue(a, &format!("{seed} emit {key}"), key)?);
        }
        (parallel_all(a, &format!("{seed} enter"), &lit)?, update)
    } else {
        let enter_idle: usize = a.add_node(&Spec::node(IDLE, &format!("{seed} enter idle")))?;
        let mid: usize = fire_count / 2;
        let mut sweep: Vec<usize> = Vec::new();
        for i in 0..fire_count {
            if i > 0 {
                sweep.push(a.add_node(&counter(&format!("{seed} step {i}"), stagger as f32))?);
            }
            sweep.push(fx::cue(a, &format!("{seed} emit {}", keys[i]), keys[i])?);
            if i == mid && keys.len() > fire_count {
                sweep.push(fx::cue(a, &format!("{seed} emit {}", keys[fire_count]), keys[fire_count])?);
            }
        }
        sweep.push(a.add_node(&Spec::node(IDLE, &format!("{seed} hold")))?);
        let chain: usize = hook::sequence(a, &format!("{seed} sweep"), &sweep)?;
        let both: usize = a.add_node(&timed(&format!("{seed} run"), &[update, chain]))?;
        (enter_idle, both)
    };
    a.add_node(
        &Spec::composite(STATE, seed)
            .prop(0, "ChildStateSyncPolicy", s32_le(0))
            .kid(enter, "Enter")
            .kid(body, "Update")
            .kid(leave, "Leave"),
    )
}

pub(super) fn apply(es: &[Entry], rf: &mut Romfs, n: &Names, st: &mut State, at: usize, values: &[(String, J)]) -> Result<(), Fail> {
    let refuse = |why: String| Refusal::new(Kind::BadValue, format!("{}: {why}", n.enemy)).at_change(at).at_card(CARD.id);
    let effect: String = param_str(&CARD, values, "effect", at)?;
    let light: String = param_str(&CARD, values, "light_effect", at)?;
    let bone: String = param_str(&CARD, values, "bone", at)?;
    let raw_offsets: String = param_str(&CARD, values, "offsets_z", at)?;
    let stagger: i32 = param_s32(&CARD, values, "stagger", at)?;
    let commands: Vec<String> = param_str_list(&CARD, values, "commands", at)?;
    if !(0..=30).contains(&stagger) {
        return Err(refuse(format!("stagger needs 0 to 30 frames, not {stagger}")).into());
    }
    for (name, v) in [("effect", &effect), ("bone", &bone)] {
        if v.is_empty() || v.len() > 64 || !v.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(refuse(format!("Invalid {name} {v:?}")).into());
        }
    }
    let Some(offsets) = offsets(&raw_offsets) else {
        return Err(refuse(format!("offsets_z needs 1 to 8 numbers separated by commas, not {raw_offsets:?}")).into());
    };
    if commands.is_empty() {
        return Err(refuse("commands is empty".into()).into());
    }
    if commands.iter().collect::<BS<&String>>().len() != commands.len() {
        return Err(refuse("commands lists one command twice".into()).into());
    }
    if !st.elink_adds.is_empty() {
        return Err(refuse("the enemy already has a weapon_vfx card".into()).into());
    }
    let add = |effect: &str, key: String, offset_z: f32| BoneFx { user: n.base.clone(), effect: effect.to_string(), bone: bone.clone(), key, offset_z };
    let mut adds: Vec<BoneFx> = offsets.iter().enumerate().map(|(i, z)| add(&effect, format!("{FIRE_KEY}{i}"), *z)).collect();
    if !light.is_empty() {
        adds.push(add(&light, LIGHT_KEY.to_string(), offsets[offsets.len() / 2]));
    }
    let keys: Vec<&str> = adds.iter().map(|x| x.key.as_str()).collect();
    let (path, _): (String, String) = ensure_bsa_slot_ainb(es, rf, n, st, "ActionSlotMainAin", at, CARD.id)?;
    let (_, a): &mut (String, Ainb) = st.ainbs.get_mut(&path).ok_or(E::Format("Missing action root graph"))?;
    if let Some(missing) = commands.iter().find(|c| a.cmd_root(c).is_none()) {
        return Err(refuse(format!("no {missing} action")).into());
    }
    let fire_count: usize = offsets.len();
    for command in &commands {
        let root: usize = a.cmd_root(command).ok_or(E::Format("Missing action command"))?;
        let state: usize = wrap(a, &format!("{} weapon vfx {command}", n.enemy), root, &keys, fire_count, stagger)?;
        set_command(a, command, state)?;
    }
    st.elink_adds = adds;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf as PB;

    use super::*;
    use crate::custom_enemies::pack::Made;
    use crate::difficulty::elink::{self, Link, Param};
    use crate::fight::apply::{apply as apply_recipe, stage_many, Applied};
    use crate::fight::recipe::{parse, Change, Layers, Recipe};
    use crate::rsizetable::{self, Rst};
    use crate::sarc;
    use crate::staging::Out;

    const ENEMY: &str = "Enemy_Dinolfos";
    const LIT: [&str; 7] = [
        "BasicAttack",
        "BasicAttack:Fast",
        "BasicAttack:FeintShort",
        "BasicAttack:FeintLong",
        "BasicAttack:FlankDouble",
        "RushAttack",
        "RushAttack:CrossRush",
    ];
    const KEYS: [&str; 6] = [
        "OotrrBladeFire0",
        "OotrrBladeFire1",
        "OotrrBladeFire2",
        "OotrrBladeFire3",
        "OotrrBladeFire4",
        "OotrrBladeLight",
    ];

    fn romfs() -> Option<Romfs> {
        let dir: PB = ootrr_game::test_romfs::path();
        if !dir.join("Pack").is_dir() {
            return None;
        }
        Romfs::open(&dir).ok()
    }

    fn shipped() -> Recipe {
        let raw: String = std::fs::read_to_string(PB::from(env!("CARGO_MANIFEST_DIR")).join("../../data/behaviors/Enemy_Dinolfos.json")).unwrap();
        Layers::enhanced(true).resolve(&parse(&raw).unwrap()).unwrap()
    }

    fn only_vfx(edits: &[(&str, J)]) -> Recipe {
        let mut r: Recipe = shipped();
        r.changes.retain(|c| matches!(c, Change::Behavior { card, .. } if card == CARD.id));
        assert_eq!(r.changes.len(), 1);
        if let Change::Behavior { values, .. } = &mut r.changes[0] {
            values.retain(|(k, _)| k != "commands");
            values.push(("commands".to_string(), J::Arr(vec![J::from("BasicAttack")])));
            for (key, v) in edits {
                values.retain(|(k, _)| k != key);
                values.push(((*key).to_string(), v.clone()));
            }
        }
        r
    }

    fn pack_entries(rf: &mut Romfs) -> Vec<Entry> {
        sarc::parse(&rf.read_zs(&pk::pack_of(ENEMY)).unwrap()).unwrap()
    }

    fn kids(a: &Ainb, i: usize) -> Vec<usize> {
        a.params[i].group(2).iter().map(|p| p.a as usize).collect()
    }

    #[test]
    fn feat_weapon_vfx_wraps_each_listed_attack_and_leaves_fire_breath_alone() {
        let Some(mut rf) = romfs() else { return };
        let es: Vec<Entry> = pack_entries(&mut rf);
        let ap: Applied = apply_recipe(&es, &shipped(), &mut rf).unwrap();
        let path: &String = ap.own.iter().find(|p| p.ends_with(".action.root.ainb")).unwrap();
        let a: Ainb = Ainb::parse(&find_entry(&ap.entries, path).unwrap().data).unwrap();
        assert!(audit(&a).is_empty(), "{:?}", audit(&a));
        for command in LIT {
            let root: usize = a.cmd_root(command).unwrap();
            assert_eq!(a.el_type(root), STATE, "{command}");
            let parts: Vec<usize> = kids(&a, root);
            assert_eq!(parts.len(), 3, "{command}");
            let run_kids: Vec<usize> = kids(&a, parts[1]);
            assert_eq!(run_kids.len(), 2, "{command}");
            let sweep_emits: Vec<usize> = kids(&a, run_kids[1]).into_iter().filter(|i| a.el_name(*i) == fx::EMIT).collect();
            let fades: Vec<usize> = kids(&a, parts[2]);
            assert_eq!(sweep_emits.len(), KEYS.len(), "{command}");
            assert!(fades.iter().all(|i| a.el_name(*i) == fx::FADE), "{command}");
            assert_eq!(fades.iter().map(|i| a.in_str(*i, "KeyName")).collect::<Vec<_>>(), KEYS.map(Some), "{command}");
        }
        assert_eq!(a.find_els(fx::FADE).len(), LIT.len() * KEYS.len());
        let breath: usize = a.cmd_root("RushAttack:FireBreath").unwrap();
        assert!(kids(&a, breath).iter().all(|i| a.el_name(*i) != fx::EMIT && kids(&a, *i).iter().all(|k| a.el_name(*k) != fx::EMIT)));
    }

    #[test]
    fn feat_weapon_vfx_stages_the_blade_effects_and_grows_the_size_entry() {
        let Some(mut rf) = romfs() else { return };
        let mut rst: Rst = rsizetable::load(&mut rf).unwrap();
        let r: Recipe = shipped();
        let (made, _): (Made, Vec<Note>) = stage_many(&mut rf, &|_| None, &rst, &[&r]).unwrap();
        let outs: Vec<&Out> = made.outs.iter().filter(|o| o.path == elink::FILE).collect();
        assert_eq!(outs.len(), 1);
        assert!(outs[0].new > outs[0].old);
        let before: u32 = rst.get(elink::FILE).unwrap();
        pk::sized(&mut rf, &mut rst, &made).unwrap();
        assert!(rst.get(elink::FILE).unwrap() > before);

        let was: Link = Link::parse(&rf.read_zs(elink::FILE).unwrap()).unwrap();
        let raw: Vec<u8> = rf.zs.decompress(&outs[0].z).unwrap();
        let l: Link = Link::parse(&raw).unwrap();
        assert_eq!(l.write().unwrap(), raw);
        let u: usize = l.user(ENEMY).unwrap();
        assert_eq!(l.users[u].calls.len(), was.users[u].calls.len() + KEYS.len());
        for (i, user) in l.users.iter().enumerate() {
            assert!(i == u || *user == was.users[i], "another effect user changed");
        }
        for (key, z) in KEYS.into_iter().zip([0.3f32, 0.6, 0.9, 1.2, 1.5, 0.9]) {
            let c: usize = l.find_key(u, key).unwrap();
            let p: &Param = l.param_at(l.users[u].calls[c].param_pos()).unwrap();
            let effect: &str = if key == LIGHT_KEY { "Enm_Fire_Burn_PointLight_00" } else { "Enm_Fire_Burn_L_00" };
            assert_eq!(p.get(fx::ASSET_NAME).and_then(|v| l.text(v)), Some(key));
            assert_eq!(p.get(fx::RUNTIME_NAME).and_then(|v| l.text(v)), Some(effect), "{key}");
            assert_eq!(p.get(fx::BONE).and_then(|v| l.text(v)), Some("Weapon_R"), "{key}");
            assert_eq!(p.get(fx::POSITION_Z), l.direct_f32(z), "{key}");
            assert!(p.get(fx::DURATION).is_none() && p.get(fx::POSITION_X).is_none(), "{key}");
        }
    }

    #[test]
    fn feat_weapon_vfx_refuses_bad_values_and_unknown_effects() {
        let Some(mut rf) = romfs() else { return };
        let es: Vec<Entry> = pack_entries(&mut rf);
        assert!(apply_recipe(&es, &only_vfx(&[]), &mut rf).is_ok());
        for bad in [
            ("offsets_z", J::from("")),
            ("offsets_z", J::from("0.3,NaN")),
            ("offsets_z", J::from("0.3,,0.5")),
            ("offsets_z", J::from("0,0,0,0,0,0,0,0,0")),
            ("bone", J::from("")),
            ("commands", J::Arr(Vec::new())),
            ("commands", J::Arr(vec![J::from("NoSuchAttack")])),
            ("commands", J::Arr(vec![J::from("BasicAttack"), J::from("BasicAttack")])),
        ] {
            let r: Recipe = only_vfx(std::slice::from_ref(&bad));
            assert!(apply_recipe(&es, &r, &mut rf).is_err(), "{bad:?}");
        }
        let rst: Rst = rsizetable::load(&mut rf).unwrap();
        for bad in [("effect", J::from("No_Such_Effect_00")), ("offsets_z", J::from("0.123457"))] {
            let r: Recipe = only_vfx(std::slice::from_ref(&bad));
            assert!(stage_many(&mut rf, &|_| None, &rst, &[&r]).is_err(), "{bad:?}");
        }
    }
}
