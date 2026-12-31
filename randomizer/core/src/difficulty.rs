pub mod ambush;
pub mod banc_rails;
pub mod boulders;
pub mod fire_boulders;
pub mod fireballs;
pub mod gates;
pub mod hazard_data;
pub mod hazards;
pub mod hook;
pub mod hurt;
pub mod invisible;
pub mod invisible_extra;
pub mod backup;
pub mod battle_bgm;
pub mod bottle_notice;
pub mod bowling;
pub mod talon;
pub mod cucco;
pub mod drops;
pub mod dupes;
pub mod encounters;
pub mod enemy_bound;
pub mod enemy_presence;
pub mod gold_presence;
pub mod spawner_presence;
pub mod leever_forbid;
pub mod enemy_seals;
pub mod enemy_shutters;
pub mod extras;
pub mod ground;
pub mod moving_ground;
pub mod horde;
pub mod fairy;
pub mod fairy_cutscene;
pub mod fast_redead;
pub mod flows;
pub use ootrr_game::elink;
pub mod fuses;
pub mod fx;
pub mod lottery;
pub mod minibosses;
pub mod minions;
pub mod regen;
pub mod respawn;
pub mod saved_flags;
pub mod spawn;
pub mod stats;
pub mod surprises;
pub mod size_data;
pub mod size_clone;
pub mod size_place;
pub mod size_shapes;
pub mod target;
pub mod timers;
pub mod wake;

use crate::enemy_rando::{data as enemy_data, plan as enemy_plan, swap_mix, swap_plando, write as enemy_write};

use std::collections::BTreeMap as BM;

use crate::error::Res;
use crate::qol::{edit_plain, edit_zs, Have};
use crate::romfs::Romfs;
use crate::sarc::{self, Entry};
use crate::settings::Settings;
use crate::staging::Out;
use crate::zs;

// Keep stable IDs for the independent combat sliders in shared settings strings.
pub const MINIBOSS_HEALTH: &str = "miniboss_health";
pub const MINIBOSS_HEALTH_NUM: u16 = 192;
pub const MINIBOSS_DAMAGE: &str = "miniboss_damage";
pub const MINIBOSS_DAMAGE_NUM: u16 = 193;
pub const MINIBOSS_SPEED: &str = "miniboss_speed";
pub const MINIBOSS_SPEED_NUM: u16 = 194;
pub const BOSS_HEALTH: &str = "boss_health";
pub const BOSS_HEALTH_NUM: u16 = 195;
pub const BOSS_DAMAGE: &str = "boss_damage";
pub const BOSS_DAMAGE_NUM: u16 = 196;
pub const BOSS_SPEED: &str = "boss_speed";
pub const BOSS_SPEED_NUM: u16 = 197;

pub const HEALTH: &str = "enemy_health";
pub const DAMAGE: &str = "enemy_damage";
pub const HURT: &str = "damage_taken";
pub const SPEED: &str = "enemy_speed";
pub const NO_HEARTS: &str = "no_heart_drops";
pub const NO_FAIRIES: &str = "no_gossip_fairies";
pub const NO_AMMO: &str = "no_ammo_drops";
pub const LOSE_HEART: &str = "lose_heart_on_death";
pub const NO_BOTTLES: &str = "no_bottles_in_combat";
pub const NO_TARGET: &str = "no_z_targeting";
pub const NO_DUPES: &str = "no_dupe_items";
pub const MORE: &str = "more_enemies";
pub const RESPAWN: &str = "enemies_respawn_sooner";
pub const MINIBOSSES: &str = "boss_minibosses";
pub const REGEN: &str = "enemy_regen";
pub const MINIONS: &str = "boss_minions";
pub const BEAN_PITCH: &str = "bean_pitch";
pub const ZORA_AMBUSH: &str = "zora_ambush";
pub const FAIRY_HELPS: &str = "fairy_helps_enemies";
pub const BACKUP: &str = "enemy_backup";
pub const GATES: &str = "enemy_gates";
pub const ENCOUNTERS: &str = "special_encounters";
pub const CUCCO: &str = "cucco_revenge";
pub const FOREST: &str = "open_forest";
pub const ENTRANCES: &str = "shuffle_entrances";
pub const SPAWN_COMBO: &str = "enemy_spawn_combo";
/// Skip Zelda Meeting: its story state removes Mido (start_state::kakariko).
pub const KAKARIKO: &str = crate::open_world::zelda::SKIP;
pub const BOWLING: &str = "unbreakable_bowling_grass";
pub const TALON: &str = "harder_talon_cuccos";
pub const FIREBALLS: &str = "fireball_storms";
pub const EXTRA_HAZARDS: &str = "extra_hazards";
pub const VOLVAGIA: &str = "volvagia_roams";
pub const MEGA_LIKE: &str = "mega_like_likes";
pub const FUSES: &str = "random_fuses";
pub const RANDOMIZER: &str = "enemy_randomizer";
pub const GROUPS: &str = "enemy_groups";
pub const MINIBOSSES_ANYWHERE: &str = "minibosses_anywhere";
pub const SIZES: &str = "enemy_sizes";
pub const SIZES_HEALTH: &str = "enemy_sizes_health";
pub const RANDOM_SIZES: &str = "random_enemy_sizes";
pub const SIZES_NOTE: &str = "Enemies come in five sizes from tiny to giant: smaller ones are faster and weaker, bigger ones slower and tougher, and each size only appears where it has room.";
pub const ONE_HIT: &str = "one_hit_bosses";
pub const INVISIBLE: &str = "invisible_enemies";

pub const HEALTH_NUM: u16 = 110;
pub const DAMAGE_NUM: u16 = 111;
pub const HURT_NUM: u16 = 148;
pub const SPEED_NUM: u16 = 112;
pub const NO_HEARTS_NUM: u16 = 113;
pub const NO_FAIRIES_NUM: u16 = 114;
pub const NO_AMMO_NUM: u16 = 115;
pub const LOSE_HEART_NUM: u16 = 116;
pub const NO_BOTTLES_NUM: u16 = 117;
pub const NO_TARGET_NUM: u16 = 124;
pub const NO_DUPES_NUM: u16 = 122;
pub const MORE_NUM: u16 = 119;
pub const RESPAWN_NUM: u16 = 123;
pub const MINIBOSSES_NUM: u16 = 120;
pub const REGEN_NUM: u16 = 118;
pub const MINIONS_NUM: u16 = 121;
pub const BEAN_PITCH_NUM: u16 = 128;
pub const ZORA_AMBUSH_NUM: u16 = 127;
pub const FAIRY_HELPS_NUM: u16 = 125;
pub const BACKUP_NUM: u16 = 126;
pub const GATES_NUM: u16 = 129;
pub const ENCOUNTERS_NUM: u16 = 130;
pub const CUCCO_NUM: u16 = 131;
pub const SPAWN_COMBO_NUM: u16 = 132;
pub const BOWLING_NUM: u16 = 139;
pub const TALON_NUM: u16 = 155;
pub const FIREBALLS_NUM: u16 = 140;
pub const EXTRA_HAZARDS_NUM: u16 = 159;
pub const VOLVAGIA_NUM: u16 = 143;
pub const MEGA_LIKE_NUM: u16 = 144;
pub const FUSES_NUM: u16 = 151;
pub const RANDOMIZER_NUM: u16 = 150;
pub const GROUPS_NUM: u16 = 761;
pub const MINIBOSSES_ANYWHERE_NUM: u16 = 762;
pub const SIZES_NUM: u16 = 145;
pub const SIZES_HEALTH_NUM: u16 = 146;
pub const RANDOM_SIZES_NUM: u16 = 621;
pub const ONE_HIT_NUM: u16 = 214;
pub const INVISIBLE_NUM: u16 = 603;

pub const NORMAL: i64 = 100;
pub const STAT_RANGE: (i64, i64) = (50, 500);
pub const HEALTH_RANGE: (i64, i64) = (stats::INSTA_KILL, 500);
pub const SPEED_RANGE: (i64, i64) = (75, 200);
pub const STAT_STEP: i64 = 25;
pub const SPEED_STEP: i64 = 5;
pub const ACTOR_PACKS: &str = "Pack/Actor";
pub const MORE_RANGE: (i64, i64) = (100, 1000);
pub const MORE_STEP: i64 = 50;
pub const EXTRA_HAZARDS_RANGE: (i64, i64) = (0, 100);
pub const EXTRA_HAZARDS_STEP: i64 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Regate {
    Draw(u32),
    Out,
}

// Percent multipliers share the ordinary enemy scale. A default group needs no actor-pack edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CombatStats {
    pub health: i64,
    pub damage: i64,
    pub speed: i64,
}

impl Default for CombatStats {
    fn default() -> Self {
        Self { health: NORMAL, damage: NORMAL, speed: NORMAL }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opts {
    pub miniboss_stats: CombatStats,
    pub boss_stats: CombatStats,
    pub health: i64,
    pub damage: i64,
    pub hurt: hurt::Hurt,
    pub speed: i64,
    pub no_hearts: bool,
    pub no_fairies: bool,
    pub no_ammo: bool,
    pub lose_heart: bool,
    pub no_bottles: bool,
    pub no_target: bool,
    pub no_dupes: bool,
    pub extra: i64,
    pub respawn: bool,
    pub minibosses: bool,
    pub regen: bool,
    pub minions: bool,
    pub fairy_helps: bool,
    pub backup: bool,
    pub gates: bool,
    pub encounters: bool,
    pub cucco: bool,
    pub bowling: bool,
    pub talon: bool,
    pub extra_hazards: i64,
    pub fuses: bool,
    pub spawn_combo: bool,
    pub mega_like: bool,
    pub mix: swap_mix::Mix,
    pub groups: Option<Vec<String>>,
    pub minibosses_anywhere: bool,
    pub random_sizes: bool,
    pub one_hit: bool,
    pub invisible: invisible::Mode,
    pub forest_open: bool,
    pub market_open: bool,
    pub shops: bool,
    pub mido_gone: bool,
    pub entrances: gates::Shuffle,
    pub timers: i64,
    pub insanity: crate::slice::support::Mode,
    pub regates: BM<String, Regate>,
}

impl Default for Opts {
    fn default() -> Opts {
        Opts { miniboss_stats: CombatStats::default(), boss_stats: CombatStats::default(), health: NORMAL, damage: NORMAL, hurt: hurt::Hurt::Normal, speed: NORMAL, no_hearts: false, no_fairies: false, no_ammo: false, lose_heart: false, no_bottles: false, no_target: false, no_dupes: false, extra: 0, respawn: false, minibosses: false, regen: false, minions: false, fairy_helps: false, backup: false, gates: false, encounters: false, cucco: false, bowling: false, talon: false, extra_hazards: 0, spawn_combo: false, mix: swap_mix::Mix::Vanilla, groups: None, minibosses_anywhere: false, random_sizes: false, one_hit: false, invisible: invisible::Mode::Default, fuses: false, mega_like: false, forest_open: false, market_open: false, shops: false, mido_gone: false, entrances: gates::Shuffle::Off, timers: NORMAL, insanity: crate::slice::support::Mode::Off, regates: BM::new() }
    }
}

fn times(pct: i64) -> String {
    let s: String = format!("{:.2}", pct as f64 / 100.0);
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

impl Opts {
    pub fn cut(&self) -> drops::Cut {
        drops::Cut { hearts: self.no_hearts, ammo: self.no_ammo }
    }

    pub fn packs(&self) -> bool {
        self.miniboss_stats != CombatStats::default() || self.boss_stats != CombatStats::default()
            || self.health != NORMAL || self.one_hit || self.damage != NORMAL || self.hurt != hurt::Hurt::Normal || self.speed != NORMAL || self.cut().any() || self.no_target || self.no_bottles
    }

    fn fitting(&self, out: bool) -> Vec<gates::Gate> {
        if !self.gates {
            return Vec::new();
        }
        gates::all().iter().filter(|g| !g.held && !(self.market_open && g.id == gates::MARKET_EXIT) && gates::active(g, self.forest_open, self.mido_gone, self.entrances) && (self.regates.get(&enemy_plan::gate_id(g.id)) == Some(&Regate::Out)) == out).cloned().collect()
    }

    pub fn gate_list(&self) -> Vec<gates::Gate> {
        self.fitting(false)
    }

    fn draw(&self, id: u8) -> u32 {
        match self.regates.get(&enemy_plan::gate_id(id)) {
            Some(Regate::Draw(n)) => *n,
            _ => 0,
        }
    }

    pub fn gates(&self) -> bool {
        !self.gate_list().is_empty()
    }

    pub fn any(&self) -> bool {
        self.packs() || self.no_fairies || self.lose_heart || self.no_bottles || self.no_dupes || self.extra > 0 || self.respawn || self.minibosses || self.regen || self.minions || self.fairy_helps || self.backup || self.encounters || self.cucco || self.bowling || self.talon || self.extra_hazards > 0 || self.spawn_combo || self.mix.on() || self.fuses || self.mega_like || self.timers != NORMAL || self.gates() || self.random_sizes
    }

    pub fn sizes(&self) -> Res<Option<&'static size_data::SizeTable>> {
        if !self.random_sizes {
            return Ok(None);
        }
        Ok(Some(size_data::table()?))
    }

    pub fn pin_life(&self) -> bool {
        self.health == stats::INSTA_KILL
    }

    pub fn notes(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        // Describe each group independently so the seed notes match the actor edits.
        for (label, combat) in [
            ("Ordinary enemies", CombatStats { health: self.health, damage: self.damage, speed: self.speed }),
            ("Minibosses", self.miniboss_stats),
            ("Bosses", self.boss_stats),
        ] {
            if combat.health == stats::INSTA_KILL {
                out.push(format!("{label} with scalable health are set to 1 health. Scripted health values are preserved."));
            } else if combat.health != NORMAL {
                out.push(format!("{label} have {} times their usual scalable health, up to 99. Scripted health values are preserved.", times(combat.health)));
            }
            if combat.damage != NORMAL {
                out.push(format!("{label} and their projectiles and grabs hit {} times as hard.", times(combat.damage)));
            }
            if combat.speed != NORMAL {
                out.push(format!("{label} are set to move and attack {} times as fast. Experimental: scripted actions can ignore this setting.", times(combat.speed)));
            }
        }
        if self.hurt != hurt::Hurt::Normal {
            out.push(hurt::note(self.hurt));
        }
        if self.regen {
            out.push("Enemies and bosses you leave alone heal. About 15 seconds after the last hit they get back one point of health every 5 seconds, up to their usual health.".to_string());
        }
        if self.backup {
            out.push(backup::NOTE.to_string());
        }
        if self.no_hearts {
            out.push("Enemies, pots, grass and other random drops never give recovery hearts. Fixed heart drops (including Spirit Temple pillars and Ganon's Tower pots) and low-health hearts become green rupees. Shuffled Recovery Hearts still appear.".to_string());
        }
        if self.no_ammo {
            let shops: &str = if self.shops { " Shopsanity is on: a special deal can take the place of a shelf that sold arrows, bombs or seeds, and the logic does not check that any ammo can still be bought, so you may find a seed where the only arrows are in the shops you cannot afford or cannot reach." } else { "" };
            out.push(format!("Enemies (including Deku Baba sticks and nuts), pots, grass and other random drops never give arrows, seeds, bombs, Bombchus, Deku Nuts or Deku Sticks. Boss-fight supplies stay (Gohma larvae, eggs and room tufts, Poe Meg, Bongo Bongo hands, before-boss pots, Ganon's Castle remedies and final battle rubble), along with fixed puzzle supplies (Stick Pot, Nut Pot, Nut Crate, and eye-switch or bomb supply spots). Logic disables Deku Baba drops and overrides free Bombchu drops.{shops}"));
        }
        if self.no_fairies {
            out.push("Playing a song at a gossip stone no longer brings out a fairy.".to_string());
        }
        if self.lose_heart {
            out.push(match flows::KEEP {
                flows::Keep::CountSave => "Each game over you continue from costs a heart container, down to three hearts. The game saves right after, so the loss stays. A bottled fairy that revives you costs nothing.".to_string(),
                flows::Keep::Count => "Each game over you continue from costs a heart container, down to three hearts. The loss lasts until you quit to the title screen. A bottled fairy that revives you costs nothing.".to_string(),
            });
        }
        if self.no_bottles {
            out.push("While the battle music plays or during a boss fight, Link shakes his head and puts the bottle away. A bottled fairy still revives you. Leevers and Moblins now start the battle music.".to_string());
        }
        if self.no_target {
            out.push("Enemies and bosses can't be locked on to. Aim assist, people, signs and everything else still work as usual.".to_string());
        }
        if self.no_dupes {
            out.push("A bottle won't take something another bottle already holds, except bugs. This covers catching things, shops, Deku Scrubs, cows, Talon and the potion shops. A refused catch can still use up what you swung at. Bottle contents from chests and other items in the seed are not blocked.".to_string());
        }
        if self.extra > 0 {
            out.push(format!("More enemies at {}x: adds the special encounters plus a share of the extra enemy spots (all of them at 10x), with their kinds drawn at random when Random enemies is on.", (self.extra + 100) as f32 / 100.0));
        }
        if self.respawn {
            out.push("Most ordinary enemies come back when you leave their room or area and return. Bosses, minibosses, Gold Skulltulas, Poes and Deku Scrubs stay beaten. Experimental, untested in the game.".to_string());
        }
        if self.minibosses {
            out.push(minibosses::note(false));
        }
        if self.minions {
            out.push(minions::NOTE.to_string());
        }
        if self.encounters {
            out.push(encounters::NOTE.to_string());
            out.push(ambush::NOTE.to_string());
            out.push(surprises::NOTE.to_string());
        }
        if self.cucco {
            out.push(cucco::NOTE.to_string());
        }
        if self.bowling {
            out.push(bowling::NOTE.to_string());
        }
        if self.talon {
            out.push(talon::NOTE.to_string());
        }
        if self.extra_hazards > 0 {
            out.push(format!("Extra hazards at {}%.", self.extra_hazards));
        }
        if self.fuses {
            out.push(fuses::NOTE.to_string());
        }
        if self.timers != NORMAL {
            out.push(timers::NOTE.to_string());
        }
        if self.spawn_combo {
            out.push(spawn::NOTE.to_string());
        }
        if self.mega_like {
            out.push(crate::custom_enemies::likelike_storage::NOTE.to_string());
        }
        if self.mix.on() {
            out.push(enemy_write::NOTE.to_string());
            out.push(swap_mix::note(self.mix));
            if let Some(gs) = &self.groups {
                if gs.is_empty() {
                    out.push("Enemy kinds: none selected, so enemies keep their original kinds.".to_string());
                } else {
                    let labels: Vec<&str> = enemy_data::SOULS.iter().filter(|(id, _, _)| gs.iter().any(|x| x == id)).map(|(_, label, _)| *label).collect();
                    out.push(format!("Enemy kinds: only {}.", labels.join(", ")));
                }
            }
            if self.minibosses_anywhere {
                out.push("Minibosses can appear in ordinary enemy spots, and miniboss rooms can hold ordinary enemies.".to_string());
            }
        }
        if self.fairy_helps {
            out.push("When you use a bottled fairy, or one revives you, every enemy and boss that is awake heals to full health too.".to_string());
        }
        match self.invisible {
            invisible::Mode::None => out.push(invisible::NOTE.to_string()),
            invisible::Mode::Extra(pct) => out.push(invisible::extra_note(pct)),
            invisible::Mode::Default => {}
        }
        if self.random_sizes {
            out.push(SIZES_NOTE.to_string());
        }
        if self.gates {
            out.extend(gate_lines(&self.gate_list(), &self.fitting(true)));
            if self.gate_list().iter().any(|g| g.new_kind == gates::LEEVER_GIANT) {
                out.push(crate::custom_enemies::leevers::NOTE.to_string());
            }
            if let Some(n) = gates::shuffle_note(self.entrances) {
                out.push(n);
            }
            if self.market_open && self.entrances != gates::Shuffle::Wide {
                out.push("Because you start as an adult behind a closed Door of Time with Enemy Souls on, the ruined Market south entrance gate is left out so its guard cannot lock you inside.".to_string());
            }
        }
        out
    }
}

fn gate_names(gs: &[gates::Gate], chest: bool) -> Vec<&str> {
    let mut v: Vec<&str> = Vec::new();
    for g in gs.iter().filter(|g| g.target.chest().is_some() == chest) {
        if !chest || !v.contains(&g.name.as_str()) {
            v.push(&g.name);
        }
    }
    v
}

fn gate_lines(on: &[gates::Gate], left: &[gates::Gate]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let walls: Vec<&str> = gate_names(on, false);
    let chests: Vec<&str> = gate_names(on, true);
    let open: Vec<&str> = gate_names(left, false);
    let shown: Vec<&str> = gate_names(left, true);
    if !walls.is_empty() {
        out.push(format!("A barrier blocks the way at {} while its guards are alive, and drops when they are beaten. At Zora's River the guards are Lizalfos added for this. The barrier and guards come back whenever the area reloads.", walls.join(", ")));
    }
    if !chests.is_empty() {
        out.push(format!("Hidden until their guards are beaten: {}.", chests.join(", ")));
    }
    if on.is_empty() && left.is_empty() {
        out.push("Enemies block the way is on, but no gate fits these entrance and forest settings, so nothing is blocked.".to_string());
    }
    if !open.is_empty() {
        out.push(format!("No barrier at {}: its guards need an item that lies behind it and is not shuffled.", open.join(", ")));
    }
    if !shown.is_empty() {
        out.push(format!("Not hidden: {}: their guards need an item that lies inside and is not shuffled.", shown.join(", ")));
    }
    out
}

fn chosen<'a>(r: Res<&'a str>, bad: &mut Vec<String>) -> Option<&'a str> {
    match r {
        Ok(t) => Some(t),
        Err(e) => {
            bad.push(e.to_string());
            None
        }
    }
}

pub fn read(s: &Settings, bad: &mut Vec<String>) -> Opts {
    // The health slider reserves its lowest stop for Insta-kill. Reject values in the gap below 0.5x.
    let mut num = |id: &str, r: (i64, i64)| -> i64 {
        match s.int(id) {
            Ok(v) if (r.0..=r.1).contains(&v) && !(r == HEALTH_RANGE && v > stats::INSTA_KILL && v < STAT_RANGE.0) => v,
            Ok(v) => {
                bad.push(format!("{id} is {v}, which is outside {} to {}", r.0, r.1));
                NORMAL
            }
            Err(e) => {
                bad.push(e.to_string());
                NORMAL
            }
        }
    };
    let health: i64 = num(HEALTH, HEALTH_RANGE);
    let damage: i64 = num(DAMAGE, STAT_RANGE);
    let speed: i64 = num(SPEED, SPEED_RANGE);
    let miniboss_stats = CombatStats {
        health: num(MINIBOSS_HEALTH, HEALTH_RANGE),
        damage: num(MINIBOSS_DAMAGE, STAT_RANGE),
        speed: num(MINIBOSS_SPEED, SPEED_RANGE),
    };
    let boss_stats = CombatStats {
        health: num(BOSS_HEALTH, HEALTH_RANGE),
        damage: num(BOSS_DAMAGE, STAT_RANGE),
        speed: num(BOSS_SPEED, SPEED_RANGE),
    };
    let extra: i64 = num(MORE, MORE_RANGE) - NORMAL;
    let extra_hazards: i64 = num(EXTRA_HAZARDS, EXTRA_HAZARDS_RANGE);
    let hurt: hurt::Hurt = chosen(s.text(HURT), bad).map(hurt::Hurt::from_setting).unwrap_or(hurt::Hurt::Normal);
    let mut flag = |id: &str| -> bool {
        s.flag(id).unwrap_or_else(|e| {
            bad.push(e.to_string());
            false
        })
    };
    let o: Opts = Opts { miniboss_stats, boss_stats, health, damage, hurt, speed, no_hearts: flag(NO_HEARTS), no_fairies: flag(NO_FAIRIES), no_ammo: flag(NO_AMMO), lose_heart: flag(LOSE_HEART), no_bottles: flag(NO_BOTTLES), no_target: flag(NO_TARGET), no_dupes: flag(NO_DUPES), extra: 0, respawn: flag(RESPAWN), minibosses: flag(MINIBOSSES), regen: flag(REGEN), minions: flag(MINIONS), fairy_helps: flag(FAIRY_HELPS), backup: flag(BACKUP), gates: flag(GATES), encounters: false, cucco: flag(CUCCO), bowling: flag(BOWLING), talon: flag(TALON), extra_hazards, spawn_combo: flag(SPAWN_COMBO), mix: swap_mix::Mix::Vanilla, groups: None, minibosses_anywhere: flag(MINIBOSSES_ANYWHERE), random_sizes: flag(RANDOM_SIZES), one_hit: flag(ONE_HIT), invisible: invisible::Mode::Default, fuses: flag(FUSES), mega_like: flag(MEGA_LIKE), forest_open: false, market_open: false, shops: false, mido_gone: false, entrances: gates::Shuffle::Off, timers: NORMAL, insanity: crate::slice::support::Mode::Off, regates: BM::new() };
    let forest_open: bool = chosen(s.text(FOREST), bad).map(|t| t == "open").unwrap_or(true);
    let market_open: bool = s.text(crate::start_age::SETTING).map(|t| t == "adult").unwrap_or(false) && s.text(crate::door_gate::SETTING).map(|t| t != crate::door_gate::OPEN).unwrap_or(false) && s.flag(crate::enemy_souls::SETTING).unwrap_or(false);
    let entrances: gates::Shuffle = chosen(s.text(ENTRANCES), bad).map(|t| gates::Shuffle::from_setting(t)).unwrap_or(gates::Shuffle::Wide);
    let shops: bool = chosen(s.text(crate::shops::plan::SETTING), bad).map(|t| t != "off").unwrap_or(false);
    let closed: bool = s.text(FOREST).map(|t| t == "closed").unwrap_or(true);
    let mido_gone: bool = !closed && s.flag(KAKARIKO).unwrap_or(false);
    let mix: swap_mix::Mix = chosen(s.text(RANDOMIZER), bad).map(swap_mix::read).unwrap_or(swap_mix::Mix::Vanilla);
    let groups: Option<Vec<String>> = match s.items(GROUPS) {
        Ok(xs) if enemy_data::SOULS.iter().all(|(g, _, _)| xs.iter().any(|x| x == g)) => None,
        Ok(xs) => Some(xs.to_vec()),
        Err(e) => {
            bad.push(e.to_string());
            None
        }
    };
    let timers: i64 = chosen(s.text(timers::SETTING), bad).and_then(timers::percent).unwrap_or(NORMAL);
    let insanity: crate::slice::support::Mode = crate::enemy_insanity::plan::read(s, bad);
    let invisible: invisible::Mode = chosen(s.text(INVISIBLE), bad).map(invisible::Mode::from_setting).unwrap_or_default();
    Opts { extra, mix, groups, timers, encounters: extra > 0, forest_open, market_open, mido_gone, entrances, shops, insanity, invisible, ..o }

}

// Actor packs can contain inherited parameters from several actors. Route each file by
// its own stem, including the boss projectiles whose names omit the usual boss prefix.
fn combat_stats(stem: &str, o: &Opts) -> CombatStats {
    const MINIBOSS_PREFIXES: &[&str] = &["Enemy_MiddleBoss_", "MiddleBoss", "Enemy_DeadHand"];
    const BOSS_PREFIXES: &[&str] = &[
        "Enemy_DungeonBoss_", "DungeonBoss", "Twinrova_Bullet_",
        "KotakeKoume", "Enemy_KotakeKoume",
        "PhantomGanon_Bullet_", "Enemy_PhantomGanonHorse",
    ];
    if MINIBOSS_PREFIXES.iter().any(|prefix| stem.starts_with(*prefix)) {
        return o.miniboss_stats;
    }
    if BOSS_PREFIXES.iter().any(|prefix| stem.starts_with(*prefix)) {
        return o.boss_stats;
    }
    CombatStats { health: o.health, damage: o.damage, speed: o.speed }
}

fn edit_entry(e: &Entry, o: &Opts) -> Res<Option<Vec<u8>>> {
    let n: &str = &e.name;
    if o.minions && n == minions::DODONGO_PARAM {
        return minions::babies(&e.data);
    }
    if let Some(s) = stats::stem(n, stats::LIFE_DIR, stats::LIFE_EXT) {
        // The existing one-hit boss override keeps its original targets and takes priority.
        if o.one_hit && stats::is_boss(s) {
            return stats::one_life(&e.data);
        }
        let health = combat_stats(s, o).health;
        return if stats::is_enemy(s) && health != NORMAL { stats::life(&e.data, health) } else { Ok(None) };
    }
    if n == stats::GANON_BOSS {
        let m: i32 = stats::boss_life(stats::GANON_LIFE, o.boss_stats.health, o.one_hit);
        return if m < stats::GANON_LIFE { stats::ganon_boss(&e.data, m) } else { Ok(None) };
    }
    if n == stats::GANON_FLY {
        let m: i32 = stats::boss_life(stats::GANON_LIFE, o.boss_stats.health, o.one_hit);
        return if m < stats::GANON_LIFE { stats::ganon_fly(&e.data, m) } else { Ok(None) };
    }
    if n == stats::KOTAKE_PARAM {
        let m: i32 = stats::boss_life(stats::KOTAKE_LIFE, o.boss_stats.health, o.one_hit);
        return if m != stats::KOTAKE_LIFE { stats::kotake_param(&e.data, m) } else { Ok(None) };
    }
    if n == stats::KOTAKE_MANAGER {
        let m: i32 = stats::boss_life(stats::KOTAKE_LIFE, o.boss_stats.health, o.one_hit);
        return if m != stats::KOTAKE_LIFE { stats::kotake_sync(&e.data, m) } else { Ok(None) };
    }
    if let Some(s) = stats::stem(n, stats::ATTACK_DIR, stats::ATTACK_EXT) {
        let damage = combat_stats(s, o).damage;
        return if stats::is_enemy_attack(s) && damage != NORMAL { stats::attack(&e.data, damage) } else { Ok(None) };
    }
    if n == hurt::FILE && o.hurt != hurt::Hurt::Normal {
        return hurt::edit(&e.data, o.hurt);
    }
    if hurt::is_grab(n)
        && let Some(stem) = stats::stem(n, hurt::GRAB_DIR, hurt::GRAB_EXT)
    {
        let damage = combat_stats(stem, o).damage;
        if o.hurt != hurt::Hurt::Normal || damage != NORMAL {
            return hurt::grab_scaled(&e.data, o.hurt, damage);
        }
    }
    if let Some(s) = stats::stem(n, stats::MOVE_DIR, stats::MOVE_EXT) {
        let speed = combat_stats(s, o).speed;
        return if stats::is_enemy(s) && !s.contains("BattleManager") && speed != NORMAL { stats::movement(&e.data, speed) } else { Ok(None) };
    }
    if let Some(s) = stats::stem(n, stats::PACE_DIR, stats::PACE_EXT) {
        let speed = combat_stats(s, o).speed;
        return if stats::is_enemy(s) && !s.contains("BattleManager") && speed != NORMAL { stats::pace(&e.data, speed) } else { Ok(None) };
    }
    if n.starts_with(drops::DIR) {
        return drops::edit(&e.data, drops::for_table(n, o.cut()));
    }
    if o.no_target
        && let Some(s) = stats::stem(n, target::DIR, target::EXT)
    {
        return if target::is_foe(s) { target::edit(&e.data) } else { Ok(None) };
    }
    Ok(None)
}

pub fn edit_pack(raw: &[u8], o: &Opts) -> Res<Option<Vec<u8>>> {
    let mut es: Vec<Entry> = sarc::parse(raw)?;
    let mut hit: bool = false;
    for e in es.iter_mut() {
        if let Some(d) = edit_entry(e, o)? {
            e.data = d;
            hit = true;
        }
    }
    if o.no_bottles {
        for (n, d) in battle_bgm::edit(&es)? {
            sarc::set(&mut es, &n, d);
            hit = true;
        }
    }
    if !hit {
        return Ok(None);
    }
    Ok(Some(sarc::write(&es)?))
}

fn pack_out(rf: &mut Romfs, have: Have, path: &str, o: &Opts) -> Res<Option<Out>> {
    let z: Vec<u8> = match have(path) {
        Some(b) => b,
        None => rf.read(path)?,
    };
    let id: Option<u32> = zs::dict_of(&z);
    let raw: Vec<u8> = rf.zs.decompress(&z)?;
    let Some(out) = edit_pack(&raw, o)? else {
        return Ok(None);
    };
    Ok(Some(Out { path: path.to_string(), old: raw.len(), new: out.len(), z: zs::compress_raw(&out, id)? }))
}

pub fn pack_files(rf: &Romfs, o: &Opts) -> Res<Vec<String>> {
    if !o.packs() {
        return Ok(if o.minions { vec![minions::DODONGO_PACK.to_string()] } else { Vec::new() });
    }
    let mut out: Vec<String> = rf.list(ACTOR_PACKS)?.into_iter().filter(|p| p.ends_with(".pack.zs")).collect();
    if o.cut().any() {
        out.push(drops::FOLIAGE.to_string());
    }
    out.sort();
    Ok(out)
}

pub fn merge(late: &mut Vec<Out>, outs: Vec<Out>) {
    for x in outs {
        match late.iter_mut().rev().find(|y| y.path == x.path) {
            Some(y) => {
                y.z = x.z;
                y.new = x.new;
            }
            None => late.push(x),
        }
    }
}

fn step(rf: &mut Romfs, outs: &mut Vec<Out>, have: Have, f: impl FnOnce(&mut Romfs, Have) -> Res<Vec<Out>>) -> Res<()> {
    let more: Vec<Out> = {
        let seen = |p: &str| -> Option<Vec<u8>> { outs.iter().find(|x| x.path == p).map(|x| x.z.clone()).or_else(|| have(p)) };
        f(rf, &seen)?
    };
    merge(outs, more);
    Ok(())
}

pub fn stage_hazards(rf: &mut Romfs, have: Have, sel: &hazard_data::Selection) -> Res<Vec<Out>> {
    stage_hazards_with_mode(rf, have, sel, crate::enemy_souls::Mode::Off)
}

pub fn stage_hazards_with_mode(rf: &mut Romfs, have: Have, sel: &hazard_data::Selection, soul_mode: crate::enemy_souls::Mode) -> Res<Vec<Out>> {
    let mut outs: Vec<Out> = Vec::new();
    if sel.dmt_boulders {
        step(rf, &mut outs, have, boulders::stage)?;
    }
    if sel.has_traps() {
        step(rf, &mut outs, have, |rf, have| hazards::stage(rf, have, sel))?;
    }
    if sel.has_giant_fireball() {
        step(rf, &mut outs, have, |rf, have| fire_boulders::stage(rf, have, sel))?;
    }
    if sel.has_fireball_storm() {
        step(rf, &mut outs, have, |rf, have| fireballs::stage(rf, have, sel, soul_mode))?;
    }
    Ok(outs)
}

pub fn write_hazard_packs(rf: &mut Romfs, pk: &crate::modpack::Pack, rst: &mut Option<crate::rsizetable::Rst>, sel: &hazard_data::Selection) -> Res<(usize, Vec<String>)> {
    let mut extra: usize = 0;
    let volvagia_lines: Vec<String> = if sel.has_roaming_volvagia() {
        let (n, l): (usize, Vec<String>) = crate::custom_enemies::volvagia::write_selection(rf, pk, rst, sel)?;
        extra += n;
        l
    } else {
        Vec::new()
    };
    if sel.has_giant_fireball() {
        extra += fire_boulders::write(rf, pk, rst)?;
    }
    if sel.has_fake_flame_wall() {
        extra += hazards::write_fake_flame_wall(rf, pk, rst)?;
    }
    if sel.has_random_fireball_storm() {
        extra += fireballs::write_random_storms(rf, pk, rst, sel)?;
    }
    Ok((extra, volvagia_lines))
}

pub fn stage(rf: &mut Romfs, o: &Opts, have: Have, seed: &str) -> Res<Vec<Out>> {
    stage_noted(rf, o, have, seed, &mut Vec::new())
}

pub fn stage_noted(rf: &mut Romfs, o: &Opts, have: Have, seed: &str, notes: &mut Vec<String>) -> Res<Vec<Out>> {
    stage_flagged(rf, o, have, seed, notes, &mut false)
}

pub fn stage_flagged(rf: &mut Romfs, o: &Opts, have: Have, seed: &str, notes: &mut Vec<String>, gates: &mut bool) -> Res<Vec<Out>> {
    stage_planned(rf, o, have, seed, &[], notes, gates, false)
}

pub fn picks(o: &Opts, seed: &str, plando: &[swap_plando::Entry]) -> Res<Vec<enemy_plan::Pick>> {
    let ed: &enemy_data::Data = enemy_data::data()?;
    Ok(enemy_plan::planned(seed, o.mix, ed, &fits(ed, o)?, plando)?.picks)
}

pub fn fits<'a>(ed: &'a enemy_data::Data, o: &Opts) -> Res<enemy_plan::Fits<'a>> {
    Ok(enemy_plan::holding(ed, enemy_plan::fits_of_sized(ed, o.minibosses_anywhere, o.groups.as_deref(), o.sizes()?), o.insanity != crate::slice::support::Mode::Off))
}

pub fn gate_picks(o: &Opts, seed: &str, base: &[enemy_plan::Pick]) -> Res<Vec<enemy_plan::Pick>> {
    let ids: Vec<(u8, u32)> = o.gate_list().into_iter().map(|g| (g.id, o.draw(g.id))).collect();
    enemy_plan::extra_gate_picks_drawn(seed, o.mix, &ids, enemy_data::data()?, base, o.groups.as_deref())
}

#[allow(clippy::too_many_arguments)]
pub fn stage_planned(rf: &mut Romfs, o: &Opts, have: Have, seed: &str, plando: &[swap_plando::Entry], notes: &mut Vec<String>, gates: &mut bool, souls: bool) -> Res<Vec<Out>> {
    let mode: crate::enemy_souls::Mode = if souls { crate::enemy_souls::Mode::Enemies } else { crate::enemy_souls::Mode::Off };
    stage_planned_mode(rf, o, have, seed, plando, notes, gates, mode)
}

#[allow(clippy::too_many_arguments)]
pub fn stage_planned_mode(rf: &mut Romfs, o: &Opts, have: Have, seed: &str, plando: &[swap_plando::Entry], notes: &mut Vec<String>, gates: &mut bool, soul_mode: crate::enemy_souls::Mode) -> Res<Vec<Out>> {
    let mut outs: Vec<Out> = Vec::new();
    for f in pack_files(rf, o)? {
        if let Some(x) = pack_out(rf, have, &f, o)? {
            outs.push(x);
        }
    }
    if o.cut().any() {
        let raw: Vec<u8> = match have(lottery::FILE) {
            Some(b) => b,
            None => rf.read(lottery::FILE)?,
        };
        if let Some(out) = lottery::edit(&raw, o.cut())? {
            outs.push(Out { path: lottery::FILE.to_string(), old: raw.len(), new: out.len(), z: out });
        }
    }
    if o.regen {
        step(rf, &mut outs, have, |rf, have| Ok(regen::stage(rf, have, ACTOR_PACKS)?.1))?;
    }
    if o.fairy_helps {
        step(rf, &mut outs, have, |rf, have| Ok(fairy::stage(rf, have, ACTOR_PACKS)?.1))?;
    }
    if o.regen {
        step(rf, &mut outs, have, |rf, have| fx::link_stage_parts(rf, have, &fx::REGEN_PARTS, fx::REGEN_FRAMES))?;
    }
    if o.fairy_helps {
        step(rf, &mut outs, have, |rf, have| fx::link_stage_parts(rf, have, &fx::FAIRY_PARTS, fx::FAIRY_FRAMES))?;
    }
    if o.mega_like {
        step(rf, &mut outs, have, |rf, have| fx::link_stage_for(rf, have, vec![crate::custom_enemies::likelike_storage::BASE.to_string()]))?;
    }
    if o.backup && soul_mode != crate::enemy_souls::Mode::Enemies {
        step(rf, &mut outs, have, |rf, have| Ok(backup::stage(rf, have, ACTOR_PACKS)?.1))?;
    }
    if o.no_fairies {
        step(rf, &mut outs, have, |rf, have| Ok(vec![edit_zs(rf, have, flows::GOSSIP_FILE, flows::no_gossip)?]))?;
    }
    if o.lose_heart {
        step(rf, &mut outs, have, |rf, have| Ok(vec![edit_zs(rf, have, flows::OVER_FILE, flows::lose_heart)?]))?;
        step(rf, &mut outs, have, |rf, have| Ok(vec![edit_zs(rf, have, flows::BOOT_FILE, flows::lose_heart_boot)?]))?;
    }
    if o.fairy_helps {
        step(rf, &mut outs, have, |rf, have| Ok(vec![edit_zs(rf, have, flows::OVER_FILE, |raw| flows::fairy_used(raw, flows::OVER_FLOW, flows::REVIVE))?]))?;
        step(rf, &mut outs, have, |rf, have| Ok(vec![edit_zs(rf, have, flows::OUT_FAIRY_FILE, |raw| flows::fairy_used(raw, flows::OUT_FAIRY_FLOW, flows::OUT_FAIRY))?]))?;
        step(rf, &mut outs, have, fairy_cutscene::stage)?;
    }
    if o.no_bottles {
        for (file, name) in flows::BOTTLE_FLOWS {
            step(rf, &mut outs, have, |rf, have| Ok(vec![edit_zs(rf, have, file, |raw| flows::no_bottles(raw, name))?]))?;
        }
        step(rf, &mut outs, have, bottle_notice::stage)?;
    }
    if o.no_dupes {
        step(rf, &mut outs, have, |rf, have| Ok(vec![edit_zs(rf, have, dupes::CATCH_FILE, |raw| dupes::entries(raw, dupes::CATCH_FLOW, &dupes::CATCH_ENTRIES, dupes::Ending::Catch))?]))?;
        step(rf, &mut outs, have, |rf, have| Ok(vec![edit_zs(rf, have, dupes::GIVE_FILE, |raw| dupes::entries(raw, dupes::GIVE_FLOW, &dupes::GIVE_ENTRIES, dupes::Ending::Give))?]))?;
        step(rf, &mut outs, have, |rf, have| Ok(vec![edit_zs(rf, have, dupes::SHOP_FILE, |raw| dupes::fronts(raw, dupes::SHOP_FLOW, &dupes::goods()))?]))?;
        for (file, name, item) in dupes::SELLERS {
            step(rf, &mut outs, have, |rf, have| Ok(vec![edit_zs(rf, have, file, |raw| dupes::fronts(raw, name, &[(None, item)]))?]))?;
        }
    }
    if o.respawn {
        for f in respawn::files() {
            step(rf, &mut outs, have, |rf, have| Ok(vec![edit_plain(rf, have, &f, respawn::always)?]))?;
        }
    }
    if o.minibosses {
        for s in &minibosses::SPOTS {
            let soul: Option<String> = minibosses::soul(soul_mode, s.mini, s.file, s.boss)?;
            step(rf, &mut outs, have, |rf, have| Ok(minibosses::one(rf, have, s, soul.as_deref())?.to_vec()))?;
        }
    }
    if o.minions {
        step(rf, &mut outs, have, |rf, have| minions::stage(rf, have, soul_mode))?;
    }
    if o.encounters {
        step(rf, &mut outs, have, |rf, have| surprises::stage(rf, have, seed, soul_mode))?;
    }
    if o.cucco {
        step(rf, &mut outs, have, cucco::stage)?;
    }
    if o.bowling {
        step(rf, &mut outs, have, bowling::stage)?;
    }
    if o.talon {
        step(rf, &mut outs, have, talon::stage)?;
    }
    if o.extra_hazards > 0 {
        let sel: hazard_data::Selection = hazard_data::select(hazard_data::data()?, o.extra_hazards as u8, seed);
        step(rf, &mut outs, have, |rf, have| stage_hazards_with_mode(rf, have, &sel, soul_mode))?;
        if let Some(n) = sel.note() {
            notes.push(n);
        }
    }
    if o.fuses {
        step(rf, &mut outs, have, fuses::stage)?;
    }
    if o.timers != NORMAL {
        step(rf, &mut outs, have, |rf, have| timers::stage(rf, have, o.timers))?;
    }
    if o.spawn_combo {
        step(rf, &mut outs, have, spawn::stage)?;
    }
    let gl: Vec<gates::Gate> = o.gate_list();
    let planned: Option<enemy_plan::Plan> = if o.mix.on() || !plando.is_empty() {
        let ed: &enemy_data::Data = enemy_data::data()?;
        Some(enemy_plan::planned(seed, o.mix, ed, &fits(ed, o)?, plando)?)
    } else {
        None
    };
    let mut gate: Vec<enemy_plan::Pick> = Vec::new();
    let mut gput: Vec<enemy_write::Put> = Vec::new();
    if !gl.is_empty() {
        let base: &[enemy_plan::Pick] = planned.as_ref().map_or(&[][..], |p| p.picks.as_slice());
        gate = gate_picks(o, seed, base)?;
        let ov: std::collections::HashMap<String, String> = base.iter().chain(gate.iter()).filter(|p| p.from != p.to).map(|p| (p.id.clone(), p.to.clone())).collect();
        step(rf, &mut outs, have, |rf, have| {
            let (x, ps): (Vec<Out>, Vec<enemy_write::Put>) = gates::stage_with_mode(rf, have, &gl, &ov, soul_mode)?;
            gput = ps;
            Ok(x)
        })?;
    }
    let mut picked: Vec<enemy_plan::Pick> = Vec::new();
    if let Some(plan) = planned {
        notes.extend(plan.warn);
        picked = plan.picks;
        let w: enemy_write::Written = {
            let seen = |p: &str| -> Option<Vec<u8>> { outs.iter().find(|x| x.path == p).map(|x| x.z.clone()).or_else(|| have(p)) };
            enemy_write::write_forced(rf, &seen, &picked, plando)?
        };
        notes.push(format!("Enemy randomizer: {} enemies changed to another kind, {} of them copied from an enemy that has links to other actors, without those links.", picked.len(), w.linked.len()));
        notes.extend(w.points);
        *gates |= w.leevers;
        merge(&mut outs, w.outs);
    }
    if o.mix.on() || !plando.is_empty() {
        step(rf, &mut outs, have, crate::custom_enemies::mad_scrub::stage)?;
    }
    let mut adds: Vec<enemy_plan::Add> = Vec::new();
    let mut puts: Vec<enemy_write::Put> = Vec::new();
    if o.extra > 0 || (!gl.is_empty() && (o.mix.on() || !plando.is_empty())) {
        let base: Vec<enemy_plan::Pick> = picked.iter().chain(gate.iter()).cloned().collect();
        let ex: enemy_plan::Extras = enemy_plan::extras_with(seed, o.mix, o.extra, enemy_data::data()?, o.groups.as_deref(), &base)?;
        notes.extend(ex.note());
        notes.extend(ex.warn);
        adds = ex.adds;
    }
    if o.extra > 0 {
        let (xs, placed): (Vec<Out>, usize) = {
            let seen = |p: &str| -> Option<Vec<u8>> { outs.iter().find(|x| x.path == p).map(|x| x.z.clone()).or_else(|| have(p)) };
            let (xs, ps, placed): (Vec<Out>, Vec<enemy_write::Put>, usize) = enemy_write::write_extras_put_with_notes(rf, &seen, &adds, notes)?;
            puts = ps;
            (xs, placed)
        };
        notes.push(format!("More enemies: {placed} extra enemies placed."));
        merge(&mut outs, xs);
    }
    if o.mix.on() || !plando.is_empty() || o.extra > 0 {
        step(rf, &mut outs, have, enemy_write::stage_drown)?;
    }
    if o.mix.on() || !plando.is_empty() || o.extra > 0 || !gl.is_empty() || o.backup || o.encounters || o.spawn_combo {
        step(rf, &mut outs, have, fast_redead::stage)?;
        notes.push(fast_redead::NOTE.to_string());
    }
    let mut size_puts: Vec<enemy_write::Put> = Vec::new();
    if o.random_sizes {
        size_puts.extend(puts.iter().filter(|p| !p.id.starts_with(ambush::ROW)).cloned());
        size_puts.extend(gput.iter().cloned());
    }
    if soul_mode.on() {
        let ed: &enemy_data::Data = enemy_data::data()?;
        let wrote: Vec<enemy_plan::Pick> = gate.iter().filter(|p| gput.iter().any(|x| x.id == p.id)).cloned().collect();
        let mut every: Vec<enemy_plan::Add> = crate::slice::enemy_rules::added(ed, &wrote);
        every.extend(adds.iter().cloned());
        let rows: Vec<enemy_bound::Row> = enemy_bound::bound_mode(ed, soul_mode, &picked, &every);
        let mut t: enemy_presence::Tally = enemy_presence::Tally::default();
        puts.extend(gput);
        step(rf, &mut outs, have, |rf, have| ambush::souled(rf, have, &rows))?;
        step(rf, &mut outs, have, |rf, have| {
            let (x, n): (Vec<Out>, enemy_presence::Tally) = enemy_presence::stage(rf, have, ed, &rows, &puts)?;
            t = n;
            Ok(x)
        })?;
        let mut st: enemy_presence::Tally = enemy_presence::Tally::default();
        step(rf, &mut outs, have, |rf, have| {
            let (x, n): (Vec<Out>, enemy_presence::Tally) = spawner_presence::stage(rf, have, soul_mode)?;
            st = n;
            Ok(x)
        })?;
        step(rf, &mut outs, have, |rf, have| leever_forbid::stage(rf, have, soul_mode))?;
        step(rf, &mut outs, have, minions::bare)?;
        step(rf, &mut outs, have, |rf, have| {
            let (x, _): (Vec<Out>, usize) = enemy_shutters::stage(rf, have, ed, &rows)?;
            Ok(x)
        })?;
        step(rf, &mut outs, have, |rf, have| {
            let (x, _): (Vec<Out>, usize) = enemy_seals::stage_mode(rf, have, ed, &rows, &gl, soul_mode)?;
            Ok(x)
        })?;
        let mut c: enemy_bound::Counts = enemy_bound::counts(&rows);
        c.multi = enemy_bound::multi(ed, &rows);
        notes.push(enemy_presence::note(&c, &t));
        notes.push(spawner_presence::note(&st));
        notes.push(leever_forbid::NOTE.to_string());
    }
    if let Some(st) = o.sizes()? {
        let ed: &enemy_data::Data = enemy_data::data()?;
        let wrote: Vec<enemy_plan::Pick> = gate.iter().filter(|p| size_puts.iter().any(|x| x.id == p.id)).cloned().collect();
        let rs: Vec<size_place::Resize> = size_place::roll(seed, ed, st, &size_place::kinds_placed(ed, &picked, &wrote, &adds), plando);
        let mut tl: size_place::Tally = size_place::Tally::default();
        step(rf, &mut outs, have, |rf, have| {
            let (x, n): (Vec<Out>, size_place::Tally) = size_place::stage(rf, have, ed, &rs, &size_puts)?;
            tl = n;
            Ok(x)
        })?;
        notes.push(size_place::note(&tl));
    }
    Ok(outs)
}

pub fn worked(rf: &mut Romfs, pk: &crate::modpack::Pack, o: &Opts, seed: &str, plando: &[swap_plando::Entry], souls: bool, late: &mut Vec<Out>) -> Res<(Vec<String>, bool)> {
    let mode: crate::enemy_souls::Mode = if souls { crate::enemy_souls::Mode::Enemies } else { crate::enemy_souls::Mode::Off };
    worked_mode(rf, pk, o, seed, plando, mode, late)
}

pub fn worked_mode(rf: &mut Romfs, pk: &crate::modpack::Pack, o: &Opts, seed: &str, plando: &[swap_plando::Entry], soul_mode: crate::enemy_souls::Mode, late: &mut Vec<Out>) -> Res<(Vec<String>, bool)> {
    let mut notes: Vec<String> = Vec::new();
    let mut gates: bool = false;
    if !o.any() && plando.is_empty() && !soul_mode.on() {
        return Ok((notes, gates));
    }
    let root: std::path::PathBuf = pk.work.join("romfs");
    let outs: Vec<Out> = crate::staging::with_staged(&root, |disk| {
        let have = |p: &str| -> Option<Vec<u8>> { late.iter().rev().find(|x| x.path == p).map(|x| x.z.clone()).or_else(|| disk(p)) };
        stage_planned_mode(rf, o, &have, seed, plando, &mut notes, &mut gates, soul_mode)
    })?;
    merge(late, outs);
    Ok((notes, gates))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::byml::{Byml, Node};
    use crate::error::Error;
    use crate::settings::Value;

    #[test]
    fn everything_is_off_by_default_and_the_settings_string_is_unchanged() {
        let mut bad: Vec<String> = Vec::new();
        let o: Opts = read(&Settings::default(), &mut bad);
        assert!(bad.is_empty());
        assert_eq!(o, Opts::default());
        assert!(!o.any() && !o.packs() && o.notes().is_empty());
        let mut s: Settings = Settings::default();
        s.set(HEALTH, Value::Int(100)).unwrap();
        s.set(NO_HEARTS, Value::Bool(false)).unwrap();
        s.set(MORE, Value::Int(100)).unwrap();
        s.set(RESPAWN, Value::Bool(false)).unwrap();
        s.set(MINIBOSSES, Value::Bool(false)).unwrap();
        s.set(REGEN, Value::Bool(false)).unwrap();
        s.set(MINIONS, Value::Bool(false)).unwrap();
        s.set(FAIRY_HELPS, Value::Bool(false)).unwrap();
        s.set(BACKUP, Value::Bool(false)).unwrap();
        s.set(GATES, Value::Bool(false)).unwrap();
        s.set(crate::enhanced_camera::SETTING, Value::Bool(false)).unwrap();
        assert_eq!(s.encode().unwrap(), Settings::default().encode().unwrap());
    }

    #[test]
    fn the_enemy_randomizer_choice_keeps_the_strings_and_files_of_its_old_checkbox() {
        let mut bad: Vec<String> = Vec::new();
        assert_eq!(read(&Settings::default(), &mut bad).mix, swap_mix::Mix::Vanilla);
        let sch: &crate::settings::Schema = crate::settings::schema();
        let mut old: crate::settings::Schema = sch.clone();
        let i: usize = old.settings.iter().position(|x| x.id == RANDOMIZER).unwrap();
        old.settings[i] = crate::settings::Setting::toggle(RANDOMIZER_NUM, RANDOMIZER, "difficulty", "Enemy randomizer", false);
        let mut on: crate::settings::Vals = old.defaults();
        let off: String = old.encode(&on).unwrap();
        assert_eq!(off, Settings::default().encode().unwrap());
        on.insert(RANDOMIZER.to_string(), Value::Bool(true));
        let was: String = old.encode(&on).unwrap();
        let mut s: Settings = Settings::default();
        s.set(RANDOMIZER, Value::s("ground")).unwrap();
        assert_eq!(s.encode().unwrap(), was);
        let back: Settings = Settings::decode(&was).unwrap().settings;
        assert_eq!(read(&back, &mut bad).mix, swap_mix::Mix::PureRandom);
        s.set(RANDOMIZER, Value::s("any")).unwrap();
        let any: String = s.encode().unwrap();
        assert_ne!(any, was);
        let o: Opts = read(&Settings::decode(&any).unwrap().settings, &mut bad);
        assert!(o.mix == swap_mix::Mix::PureRandom && o.any() && !o.packs());
        assert_eq!(o.notes(), vec![enemy_write::NOTE.to_string(), swap_mix::note(swap_mix::Mix::PureRandom)]);
        for (v, want) in [(true, "ground"), (false, "off")] {
            let j: crate::json::Json = crate::json::Json::obj().with(RANDOMIZER, crate::json::Json::Bool(v));
            let l: Settings = Settings::from_json(&j).unwrap().settings;
            assert_eq!(l.text(RANDOMIZER).unwrap(), want);
        }
        assert!(bad.is_empty(), "{bad:?}");
        let c: &crate::settings::Setting = sch.get(RANDOMIZER).unwrap();
        let old: Vec<&str> = vec!["off", "ground", "any", "logic", "all", swap_mix::EVERY];
        assert_eq!(c.choices.iter().take(old.len()).map(|x| x.id.as_str()).collect::<Vec<&str>>(), old);
        assert!(c.choices.iter().skip(1).take(old.len() - 1).all(|x| x.hidden));
        s.set(RANDOMIZER, Value::s("logic")).unwrap();
        let o: Opts = read(&s, &mut bad);
        assert!(o.mix == swap_mix::Mix::PureRandom && o.any());
        assert!(o.notes().iter().any(|n| n == enemy_write::NOTE));
        let logic: String = s.encode().unwrap();
        s.set(RANDOMIZER, Value::s("all")).unwrap();
        let all: String = s.encode().unwrap();
        assert_ne!(all, logic);
        let o: Opts = read(&Settings::decode(&all).unwrap().settings, &mut bad);
        assert!(o.mix == swap_mix::Mix::PureRandom && o.any());
        assert!(o.notes().iter().any(|n| n == enemy_write::NOTE));
        s.set(RANDOMIZER, Value::s(swap_mix::EVERY)).unwrap();
        let every: String = s.encode().unwrap();
        assert_ne!(every, all);
        let e: Opts = read(&Settings::decode(&every).unwrap().settings, &mut bad);
        assert!(e.mix == swap_mix::Mix::PureRandom);
        assert_eq!(e.notes().len(), o.notes().len());
        assert!(e.notes().iter().any(|n| n == enemy_write::NOTE));
        assert_eq!(e, o);
        assert_eq!(swap_mix::legacy(RANDOMIZER, Value::Bool(true)), Value::s("ground"));
        assert_eq!(swap_mix::legacy(MORE, Value::Bool(true)), Value::Bool(true));
    }

    #[test]
    fn each_enemy_mode_reads_as_every_enemy_with_its_mix_and_an_old_string_reads_as_before() {
        let mut bad: Vec<String> = Vec::new();
        let mut s: Settings = Settings::default();
        s.set(RANDOMIZER, Value::s("ground")).unwrap();
        let old: String = s.encode().unwrap();
        let o: Opts = read(&Settings::decode(&old).unwrap().settings, &mut bad);
        assert_eq!(o.mix, swap_mix::Mix::PureRandom);
        let mut seen: Vec<String> = Vec::new();
        for (n, m) in swap_mix::MIXES {
            s.set(RANDOMIZER, Value::s(n)).unwrap();
            let t: String = s.encode().unwrap();
            assert!(!seen.contains(&t) && t != old);
            seen.push(t.clone());
            let back: Settings = Settings::decode(&t).unwrap().settings;
            assert_eq!(back.text(RANDOMIZER).unwrap(), *n);
            let o: Opts = read(&back, &mut bad);
            assert_eq!(o.mix, *m);
            assert!(o.notes().contains(&swap_mix::note(*m)) && o.notes().iter().any(|x| x == enemy_write::NOTE));
        }
        s.set(RANDOMIZER, Value::s(swap_mix::EVERY)).unwrap();
        let every: Opts = read(&s, &mut bad);
        s.set(RANDOMIZER, Value::s("random")).unwrap();
        assert_eq!(every, read(&s, &mut bad));
        s.set(RANDOMIZER, Value::s("off")).unwrap();
        let o: Opts = read(&s, &mut bad);
        assert!(!o.any() && o.notes().is_empty());
        assert!(bad.is_empty(), "{bad:?}");
    }

    #[test]
    fn an_old_string_or_file_with_every_enemy_and_its_mix_reads_as_that_mode() {
        let sch: &crate::settings::Schema = crate::settings::schema();
        let mut old: crate::settings::Schema = sch.clone();
        let mut mix: crate::settings::Setting = crate::settings::Setting::choice(swap_mix::OLD.0, swap_mix::OLD.1, "difficulty", "Enemy mix", "random");
        for (n, _) in swap_mix::MIXES {
            mix = mix.opt(n, n, "");
        }
        old.settings.push(mix);
        for (scope, n, want) in [(swap_mix::EVERY, "shuffle", "shuffle"), (swap_mix::EVERY, "random", "random"), (swap_mix::EVERY, "very_hard", "very_hard"), ("ground", "hard", "ground"), ("all", "even", "all")] {
            let mut v: crate::settings::Vals = old.defaults();
            v.insert(RANDOMIZER.to_string(), Value::s(scope));
            v.insert(swap_mix::OLD.1.to_string(), Value::s(n));
            let t: String = old.encode(&v).unwrap();
            let (got, w) = sch.decode(&t).unwrap();
            assert_eq!(got.get(RANDOMIZER), Some(&Value::s(want)), "{scope} {n}");
            assert_eq!(w.len(), usize::from(scope != swap_mix::EVERY && n != "random"), "{scope} {n}: {w:?}");
            let j: crate::json::Json = crate::json::Json::obj().with(RANDOMIZER, crate::json::Json::Str(scope.to_string())).with(swap_mix::OLD.1, crate::json::Json::Str(n.to_string()));
            let l: Settings = Settings::from_json(&j).unwrap().settings;
            assert_eq!(l.text(RANDOMIZER).unwrap(), want, "json {scope} {n}");
        }
    }

    #[test]
    fn the_settings_page_shows_one_enemy_choice_of_off_and_the_six_modes() {
        let j: crate::json::Json = crate::settings::export::schema_json(crate::settings::schema(), &[]);
        let all: &[crate::json::Json] = j.get("settings").and_then(|x| x.as_arr()).unwrap();
        let ids: Vec<&str> = all.iter().filter_map(|x| x.get("id").and_then(|i| i.as_str())).collect();
        assert!(!ids.iter().any(|i| *i == "enemy_mix"));
        let r: &crate::json::Json = all.iter().find(|x| x.get("id").and_then(|i| i.as_str()) == Some(RANDOMIZER)).unwrap();
        let shown: Vec<&str> = r.get("choices").and_then(|x| x.as_arr()).unwrap().iter().filter(|c| c.get("hidden").is_none()).filter_map(|c| c.get("id").and_then(|i| i.as_str())).collect();
        assert_eq!(shown, vec!["off", "very_easy", "easy", "shuffle", "hard", "very_hard", "random"]);
    }

    #[test]
    fn enemy_randomizer_wire_codes_preserve_old_strings_and_round_trip_very_easy() {
        let sch: &crate::settings::Schema = crate::settings::schema();
        let mut old: crate::settings::Schema = sch.clone();
        let idx: usize = old.settings.iter().position(|x| x.id == RANDOMIZER).unwrap();
        let mut legacy_setting: crate::settings::Setting = crate::settings::Setting::choice(RANDOMIZER_NUM, RANDOMIZER, "difficulty", "Random enemies", "off").tip("t");
        let historical: [(&str, &str, swap_mix::Mix); 12] = [
            ("off", "off", swap_mix::Mix::Vanilla),
            ("ground", "ground", swap_mix::Mix::PureRandom),
            ("any", "any", swap_mix::Mix::PureRandom),
            ("logic", "logic", swap_mix::Mix::PureRandom),
            ("all", "all", swap_mix::Mix::PureRandom),
            ("every", "every", swap_mix::Mix::PureRandom),
            ("even", "even", swap_mix::Mix::PureRandom),
            ("shuffle", "shuffle", swap_mix::Mix::Shuffle),
            ("easier", "easy", swap_mix::Mix::Easy),
            ("random", "random", swap_mix::Mix::PureRandom),
            ("harder", "hard", swap_mix::Mix::Hard),
            ("nightmare", "very_hard", swap_mix::Mix::VeryHard),
        ];
        for (old_id, _, _) in historical {
            legacy_setting = legacy_setting.opt(old_id, old_id, "");
        }
        old.settings[idx] = legacy_setting;
        let cur: &crate::settings::Setting = sch.get(RANDOMIZER).unwrap();
        let mut bad: Vec<String> = Vec::new();
        for (code, (old_id, new_id, mix)) in historical.iter().enumerate() {
            assert_eq!(cur.choice_wire(new_id), Some(code), "{new_id}");
            assert_eq!(cur.choice_by_wire(code as u32).map(|c| c.id.as_str()), Some(*new_id), "code {code}");
            let mut v: crate::settings::Vals = old.defaults();
            v.insert(RANDOMIZER.to_string(), Value::s(old_id));
            let encoded: String = old.encode(&v).unwrap();
            let decoded: Settings = Settings::decode(&encoded).unwrap().settings;
            let want_decoded: &str = if *old_id == swap_mix::EVERY { "random" } else { *new_id };
            assert_eq!(decoded.text(RANDOMIZER).unwrap(), want_decoded, "decode {old_id} (code {code})");
            assert_eq!(read(&decoded, &mut bad).mix, *mix, "mix {old_id} (code {code})");
            if *old_id != swap_mix::EVERY {
                assert_eq!(decoded.encode().unwrap(), encoded, "re-encode {old_id} (code {code})");
            }
        }
        assert_eq!(cur.choice_wire("very_easy"), Some(12));
        assert_eq!(cur.choice_by_wire(12).map(|c| c.id.as_str()), Some("very_easy"));
        let mut s: Settings = Settings::default();
        s.set(RANDOMIZER, Value::s("very_easy")).unwrap();
        let t: String = s.encode().unwrap();
        let back: Settings = Settings::decode(&t).unwrap().settings;
        assert_eq!(back.text(RANDOMIZER).unwrap(), "very_easy");
        assert_eq!(read(&back, &mut bad).mix, swap_mix::Mix::VeryEasy);
        assert!(bad.is_empty(), "{bad:?}");
    }

    #[test]
    fn legacy_enemy_randomizer_choice_names_load_through_json_and_presets() {
        let mut bad: Vec<String> = Vec::new();
        for (alias, canonical, mix) in [("easier", "easy", swap_mix::Mix::Easy), ("harder", "hard", swap_mix::Mix::Hard), ("nightmare", "very_hard", swap_mix::Mix::VeryHard)] {
            let j: crate::json::Json = crate::json::Json::obj().with(RANDOMIZER, crate::json::Json::Str(alias.to_string()));
            let l: Settings = Settings::from_json(&j).unwrap().settings;
            assert_eq!(l.text(RANDOMIZER).unwrap(), canonical, "json {alias}");
            assert_eq!(read(&l, &mut bad).mix, mix, "json mix {alias}");
            let text: String = format!(r#"{{"id":"old_{alias}","name":"Old","tip":"t","settings":{{"{RANDOMIZER}":"{alias}"}}}}"#);
            let p: crate::settings::presets::Preset = crate::settings::presets::parse(&text).unwrap();
            let applied: Settings = p.apply(&Settings::default()).unwrap();
            assert_eq!(applied.text(RANDOMIZER).unwrap(), canonical, "preset {alias}");
            assert_eq!(read(&applied, &mut bad).mix, mix, "preset mix {alias}");
        }
        assert!(bad.is_empty(), "{bad:?}");
    }

    #[test]
    fn an_old_enemy_randomizer_checkbox_loads_through_every_reader() {
        let mut bad: Vec<String> = Vec::new();
        let d: std::path::PathBuf = std::env::temp_dir().join(format!("ootrr_old_rando_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        for (v, want) in [(true, swap_mix::Mix::PureRandom), (false, swap_mix::Mix::Vanilla)] {
            let j: crate::json::Json = crate::json::Json::obj().with(RANDOMIZER, crate::json::Json::Bool(v));
            let l: Settings = Settings::from_json(&j).unwrap().settings;
            assert_eq!(read(&l, &mut bad).mix, want);
            let id: String = format!("old{}", v as u8);
            let text: String = format!(r#"{{"id":"{id}","name":"Old","tip":"t","settings":{{"{RANDOMIZER}":{v}}}}}"#);
            let p: crate::settings::presets::Preset = crate::settings::presets::parse(&text).unwrap();
            assert_eq!(read(&p.apply(&Settings::default()).unwrap(), &mut bad).mix, want);
            std::fs::write(d.join(format!("{id}.json")), &text).unwrap();
            let s: String = l.encode().unwrap();
            assert_eq!(read(&Settings::decode(&s).unwrap().settings, &mut bad).mix, want);
        }
        let ps: Vec<crate::settings::presets::Preset> = crate::settings::presets::load_dir(&d).unwrap();
        let got: Vec<swap_mix::Mix> = ps.iter().map(|p| read(&p.apply(&Settings::default()).unwrap(), &mut bad).mix).collect();
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(got, vec![swap_mix::Mix::Vanilla, swap_mix::Mix::PureRandom]);
        assert!(bad.is_empty(), "{bad:?}");
    }

    #[test]
    fn the_enemy_groups_setting_defaults_all_ticked_and_round_trips() {
        let mut bad: Vec<String> = Vec::new();
        let def: Settings = Settings::default();
        assert!(def.is_enabled(GROUPS));
        let o: Opts = read(&def, &mut bad);
        assert!(bad.is_empty() && o.groups.is_none());
        let mut s: Settings = Settings::default();
        s.set(RANDOMIZER, Value::s("random")).unwrap();
        assert!(s.is_enabled(GROUPS));
        let all_on: String = s.encode().unwrap();
        let o_all: Opts = read(&Settings::decode(&all_on).unwrap().settings, &mut bad);
        assert!(bad.is_empty() && o_all.groups.is_none());
        s.set(GROUPS, Value::set(&["stalfos", "keese", "stalchild"])).unwrap();
        let sub: String = s.encode().unwrap();
        assert_ne!(sub, all_on);
        let back: Settings = Settings::decode(&sub).unwrap().settings;
        let o_sub: Opts = read(&back, &mut bad);
        assert!(bad.is_empty());
        assert_eq!(o_sub.groups, Some(vec!["keese".to_string(), "stalchild".to_string(), "stalfos".to_string()]));
        assert!(o_sub.notes().iter().any(|n| n.contains("Enemy kinds: only Keese, Stalchildren, Stalfos.")));
        s.set(GROUPS, Value::set(&[])).unwrap();
        let o_empty: Opts = read(&s, &mut bad);
        assert_eq!(o_empty.groups, Some(Vec::new()));
        assert!(o_empty.notes().iter().any(|n| n.contains("none selected")));
        s.set(RANDOMIZER, Value::s("off")).unwrap();
        s.normalize();
        assert!(s.is_enabled(GROUPS));
        assert_eq!(read(&s, &mut bad).groups, Some(Vec::new()));
    }

    #[test]
    fn random_enemy_sizes_is_read_and_defaults_off() {
        let mut bad: Vec<String> = Vec::new();
        let o: Opts = read(&Settings::default(), &mut bad);
        assert!(bad.is_empty() && !o.random_sizes && !o.any());
        assert_eq!(o, Opts::default());
        let sch: &crate::settings::Schema = crate::settings::schema();
        let set: &crate::settings::Setting = sch.get(RANDOM_SIZES).unwrap();
        assert_eq!((set.num, set.default.clone()), (RANDOM_SIZES_NUM, Value::Bool(false)));
        assert!(RANDOM_SIZES_NUM >= 600, "fork-only settings take numbers from 600 up");
        assert_eq!(sch.settings.iter().filter(|x| x.num == RANDOM_SIZES_NUM).count(), 1);
        assert!(crate::settings::list::retired_num(RANDOM_SIZES_NUM).is_none() && !crate::settings::list::retired_id(RANDOM_SIZES));
        let nums: std::collections::BTreeSet<u16> = sch.settings.iter().map(|x| x.num).collect();
        assert_eq!(nums.len(), sch.settings.len(), "two settings share a number");
        let mut s: Settings = Settings::default();
        s.set(RANDOM_SIZES, Value::Bool(true)).unwrap();
        let o: Opts = read(&s, &mut bad);
        assert!(bad.is_empty() && o.random_sizes);
        assert!(o.any() && !o.packs() && !o.pin_life());
        assert_eq!(o.notes(), vec![SIZES_NOTE.to_string()]);
        assert!(o.sizes().unwrap().is_some() && Opts::default().sizes().unwrap().is_none());
        assert!(Opts { health: stats::INSTA_KILL, ..o.clone() }.pin_life());
    }

    #[test]
    fn feat_invisible_enemies_none_reads_as_visible_and_notes_it_and_default_does_not() {
        let mut bad: Vec<String> = Vec::new();
        let mut s: Settings = Settings::default();
        let o: Opts = read(&s, &mut bad);
        assert!(bad.is_empty() && o.invisible == invisible::Mode::Default);
        assert!(!o.notes().iter().any(|n| n == invisible::NOTE));
        s.set(INVISIBLE, Value::s(invisible::NONE)).unwrap();
        let o: Opts = read(&s, &mut bad);
        assert!(bad.is_empty() && o.invisible == invisible::Mode::None);
        assert_eq!(o.notes(), vec![invisible::NOTE.to_string()]);
        for (choice, pct) in [(invisible::RARELY, invisible::PCT_RARELY), (invisible::UNCOMMONLY, invisible::PCT_UNCOMMONLY), (invisible::COMMONLY, invisible::PCT_COMMONLY)] {
            s.set(INVISIBLE, Value::s(choice)).unwrap();
            let o: Opts = read(&s, &mut bad);
            assert!(bad.is_empty() && o.invisible == invisible::Mode::Extra(pct), "{choice}");
            assert_eq!(o.notes(), vec![invisible::extra_note(pct)]);
        }
    }

    #[test]
    fn the_size_setting_leaves_the_enemy_plan_alone_when_off_and_only_widens_it_when_on() {
        let off: Opts = Opts { mix: swap_mix::Mix::PureRandom, ..Opts::default() };
        let on: Opts = Opts { random_sizes: true, ..off.clone() };
        let ed: &enemy_data::Data = enemy_data::data().unwrap();
        let old: Vec<enemy_plan::Pick> = enemy_plan::plan_with("p", off.mix, ed, &[], off.minibosses_anywhere, None).unwrap();
        assert_eq!(picks(&off, "p", &[]).unwrap(), old);
        let wide: Vec<enemy_plan::Pick> = picks(&on, "p", &[]).unwrap();
        assert_eq!(wide, picks(&on, "p", &[]).unwrap());
        let f: enemy_plan::Fits = fits(ed, &on).unwrap();
        for k in &wide {
            let i: usize = ed.placements.iter().position(|p| p.id == k.id).unwrap();
            assert!(f.at[i].iter().any(|x| x.id == k.to), "{} {}", k.id, k.to);
        }
    }

    #[test]
    fn the_old_size_settings_are_retired_and_still_import() {
        let real: &crate::settings::Schema = crate::settings::schema();
        for (n, id) in [(SIZES_NUM, SIZES), (SIZES_HEALTH_NUM, SIZES_HEALTH)] {
            assert!(real.by_num(n).is_none() && real.get(id).is_none(), "{id}");
            assert_eq!(crate::settings::list::retired_num(n), Some(id));
        }
        let j: crate::json::Json = crate::json::parse("{\"enemy_sizes\": \"wild\", \"enemy_sizes_health\": true}").unwrap();
        let l: crate::settings::Loaded = Settings::from_json(&j).unwrap();
        assert_eq!(l.settings.encode().unwrap(), Settings::default().encode().unwrap());
        assert_eq!(l.warnings, vec!["setting enemy_sizes was removed, its value is ignored".to_string(), "setting enemy_sizes_health was removed, its value is ignored".to_string()]);
        let mut bad: Vec<String> = Vec::new();
        assert!(!read(&l.settings, &mut bad).random_sizes && bad.is_empty());
        assert!(crate::settings::list::retired_id(SIZES) && crate::settings::list::retired_id(SIZES_HEALTH));
        let mut old: crate::settings::Schema = real.clone();
        old.settings.push(
            crate::settings::Setting::choice(SIZES_NUM, SIZES, "difficulty", "Sizes", "off")
                .opt("off", "Off", "")
                .opt("mild", "Mild", "")
                .opt("wild", "Wild", ""),
        );
        old.settings.push(crate::settings::Setting::toggle(SIZES_HEALTH_NUM, SIZES_HEALTH, "difficulty", "Health", false));
        let mut v: crate::settings::Vals = old.defaults();
        v.insert(SIZES.to_string(), Value::s("wild"));
        v.insert(SIZES_HEALTH.to_string(), Value::Bool(true));
        let t: String = old.encode(&v).unwrap();
        let l: crate::settings::Loaded = Settings::decode(&t).unwrap();
        assert_eq!(l.warnings.len(), 2, "{:?}", l.warnings);
        assert!(l.warnings.iter().any(|w| w.contains(SIZES) && w.contains("removed")));
        assert!(l.warnings.iter().any(|w| w.contains(SIZES_HEALTH) && w.contains("removed")));
        let o: Opts = read(&l.settings, &mut bad);
        assert!(bad.is_empty() && !o.random_sizes && !o.any());
    }

    #[test]
    fn the_gates_follow_the_forest_and_entrance_settings() {
        let mut s: Settings = Settings::default();
        s.set(GATES, Value::Bool(true)).unwrap();
        let mut bad: Vec<String> = Vec::new();
        let o: Opts = read(&s, &mut bad);
        assert!(bad.is_empty() && o.gates() && o.any() && !o.packs());
        let live: usize = gates::all().iter().filter(|g| !g.held).count();
        assert_eq!(o.gate_list().len(), live);
        let has_chest: bool = o.gate_list().iter().any(|g| g.target.chest().is_some());
        assert_eq!(o.notes().len(), 1 + usize::from(has_chest));
        if has_chest {
            assert!(o.notes().iter().any(|n| n.starts_with("Hidden until their guards are beaten:")), "{:?}", o.notes());
        }
        s.set(FOREST, Value::s("open")).unwrap();
        let o: Opts = read(&s, &mut bad);
        assert!(o.gates() && o.gate_list().len() == live - 1);
        s.set(KAKARIKO, Value::Bool(true)).unwrap();
        let o: Opts = read(&s, &mut bad);
        assert!(o.mido_gone && o.gate_list().len() == live - 1);
        s.set(KAKARIKO, Value::Bool(false)).unwrap();
        s.set(ENTRANCES, Value::s("dungeons")).unwrap();
        let o: Opts = read(&s, &mut bad);
        assert!(o.entrances == gates::Shuffle::Dungeons && o.gates());
        let expected_dungeons: Vec<u8> = gates::all().iter().filter(|g| !g.held && !g.beyond_dungeon_door).map(|g| g.id).collect();
        assert_eq!(o.gate_list().iter().map(|g| g.id).collect::<Vec<u8>>(), expected_dungeons);
        assert!(o.notes().iter().any(|n| n.contains("dungeon entrances are shuffled")));
        s.set(ENTRANCES, Value::s("everything")).unwrap();
        let o: Opts = read(&s, &mut bad);
        assert!(o.entrances == gates::Shuffle::Wide && !o.gates());
        let off: Opts = Opts { gates: false, ..Opts::default() };
        assert!(off.gate_list().is_empty() && !off.any() && off.notes().is_empty());
    }

    fn watched(id: u8) -> Vec<String> {
        enemy_data::data().unwrap().gates[&enemy_plan::gate_id(id)].watches.iter().map(|w| w.placement.clone()).collect()
    }

    #[test]
    fn feat_a_left_out_gate_has_no_barrier_guards_or_logic_and_the_notes_name_it() {
        let ed: &enemy_data::Data = enemy_data::data().unwrap();
        let mode: crate::enemy_souls::Mode = crate::enemy_souls::Mode::Enemies;
        let o: Opts = Opts { gates: true, mix: swap_mix::Mix::PureRandom, ..Opts::default() };
        let full: Vec<gates::Gate> = o.gate_list();
        let all: Vec<enemy_plan::Pick> = gate_picks(&o, "left-out", &[]).unwrap();
        let ids: Vec<u8> = full.iter().map(|g| g.id).collect();
        let terms: Vec<crate::slice::enemy_rules::Term> = crate::slice::enemy_rules::terms_mode_for(&all, Some(&ids), ed, mode).unwrap();
        let mut termed: usize = 0;
        for g in &full {
            let gid: String = enemy_plan::gate_id(g.id);
            let x: Opts = Opts { regates: BM::from([(gid.clone(), Regate::Out)]), ..o.clone() };
            let rest: Vec<gates::Gate> = full.iter().filter(|h| h.id != g.id).cloned().collect();
            assert_eq!(x.gate_list(), rest, "{gid}");
            let mine: Vec<String> = watched(g.id);
            let picks: Vec<enemy_plan::Pick> = gate_picks(&x, "left-out", &[]).unwrap();
            assert!(!mine.is_empty() && all.iter().any(|p| mine.contains(&p.id)), "{gid}");
            assert_eq!(picks, all.iter().filter(|p| !mine.contains(&p.id)).cloned().collect::<Vec<enemy_plan::Pick>>(), "{gid}");
            let rids: Vec<u8> = x.gate_list().iter().map(|h| h.id).collect();
            let ts: Vec<crate::slice::enemy_rules::Term> = crate::slice::enemy_rules::terms_mode_for(&picks, Some(&rids), ed, mode).unwrap();
            termed += usize::from(terms.iter().any(|t| t.gate == gid));
            assert!(!ts.iter().any(|t| t.gate == gid), "{gid} still has a logic rule");
            let notes: Vec<String> = x.notes();
            let left: &str = if g.target.chest().is_some() { "Not hidden: " } else { "No barrier at" };
            assert!(notes.iter().any(|n| n.starts_with(left) && n.contains(&g.name)), "{gid}: {notes:?}");
            let named: String = format!("A barrier blocks the way at {} while", rest.iter().filter(|h| h.target.chest().is_none()).map(|h| h.name.as_str()).collect::<Vec<&str>>().join(", "));
            assert!(notes.iter().any(|n| n.starts_with(&named)), "{gid}: {notes:?}");
        }
        println!("LEFT OUT gates {} with a logic rule before {termed}", full.len());
        assert!(full.len() > 1 && termed > 0);
        let none: Opts = Opts { regates: full.iter().map(|g| (enemy_plan::gate_id(g.id), Regate::Out)).collect(), ..o.clone() };
        let notes: Vec<String> = none.notes();
        assert!(none.gate_list().is_empty() && !none.gates() && gate_picks(&none, "left-out", &[]).unwrap().is_empty());
        assert!(notes.iter().any(|n| n.starts_with("No barrier at")) && notes.iter().any(|n| n.starts_with("Not hidden: ")) && !notes.iter().any(|n| n.contains("no gate fits") || n.starts_with("A barrier blocks the way") || n.starts_with("Hidden until")), "{notes:?}");
    }

    fn chest_gate(g: &gates::Gate, name: &str) -> gates::Gate {
        let t: crate::enemy_rando::gate_lock::Target = crate::enemy_rando::gate_lock::Target::Chest { name: name.to_string(), map: g.map.clone(), chest: 1 };
        gates::Gate { name: name.to_string(), target: t, ..g.clone() }
    }

    #[test]
    fn feat_the_build_report_names_each_hidden_chest_once_and_no_barrier_at_it() {
        let walls: Vec<gates::Gate> = Opts { gates: true, ..Opts::default() }.gate_list().into_iter().filter(|g| g.target.chest().is_none()).collect();
        let (w0, w1): (gates::Gate, gates::Gate) = (walls[0].clone(), walls[1].clone());
        let a: gates::Gate = chest_gate(&w0, "Chest A");
        let b: gates::Gate = chest_gate(&w1, "Chest B");
        let c: gates::Gate = chest_gate(&w0, "Chest C");
        let on: Vec<gates::Gate> = walls[2..].iter().cloned().chain([a.clone(), a.clone(), b.clone()]).collect();
        let names: String = walls[2..].iter().map(|g| g.name.as_str()).collect::<Vec<&str>>().join(", ");
        let barrier: String = format!("A barrier blocks the way at {names} while its guards are alive, and drops when they are beaten. At Zora's River the guards are Lizalfos added for this. The barrier and guards come back whenever the area reloads.");
        let open: String = format!("No barrier at {}, {}: its guards need an item that lies behind it and is not shuffled.", w0.name, w1.name);
        let hidden: String = "Hidden until their guards are beaten: Chest A, Chest B.".to_string();
        let shown: String = "Not hidden: Chest C: their guards need an item that lies inside and is not shuffled.".to_string();
        let lines: Vec<String> = gate_lines(&on, &[w0.clone(), c.clone(), c, w1.clone()]);
        println!("{lines:#?}");
        assert_eq!(lines, vec![barrier.clone(), hidden.clone(), open.clone(), shown]);
        assert_eq!(gate_lines(&walls[2..], &[w0, w1]), vec![barrier, open]);
        assert_eq!(gate_lines(&[a.clone(), b, a], &[]), vec![hidden]);
        assert_eq!(gate_lines(&[], &[]), vec!["Enemies block the way is on, but no gate fits these entrance and forest settings, so nothing is blocked.".to_string()]);
    }

    #[test]
    fn feat_a_redrawn_gate_in_the_options_changes_only_its_own_guards() {
        let ed: &enemy_data::Data = enemy_data::data().unwrap();
        let o: Opts = Opts { gates: true, mix: swap_mix::Mix::PureRandom, ..Opts::default() };
        let g: gates::Gate = o.gate_list().into_iter().find(|g| enemy_plan::redrawable(ed, o.mix, &enemy_plan::gate_id(g.id))).unwrap();
        let mine: Vec<String> = watched(g.id);
        let before: Vec<enemy_plan::Pick> = gate_picks(&o, "options", &[]).unwrap();
        let mut moved: usize = 0;
        for n in 1..=20 {
            let x: Opts = Opts { regates: BM::from([(enemy_plan::gate_id(g.id), Regate::Draw(n))]), ..o.clone() };
            assert_eq!(x.gate_list(), o.gate_list());
            let now: Vec<enemy_plan::Pick> = gate_picks(&x, "options", &[]).unwrap();
            assert_eq!(now.len(), before.len());
            for (a, b) in now.iter().zip(&before) {
                if mine.contains(&a.id) {
                    moved += usize::from(a != b);
                } else {
                    assert_eq!(a, b, "draw {n}");
                }
            }
        }
        println!("OPTIONS gate {}: {moved} guard draws differ from draw 0", g.id);
        assert!(moved > 0);
    }

    #[test]
    fn feat_a_left_out_gate_writes_no_files() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let o: Opts = Opts { gates: true, ..Opts::default() };
        let g: gates::Gate = o.gate_list()[0].clone();
        let x: Opts = Opts { regates: BM::from([(enemy_plan::gate_id(g.id), Regate::Out)]), ..o.clone() };
        let tag: String = format!("{}{:02}", gates::PREFIX, g.id);
        let with: Vec<Out> = stage(&mut rf, &o, &none, "left-out").unwrap();
        let without: Vec<Out> = stage(&mut rf, &x, &none, "left-out").unwrap();
        let mine: Vec<&str> = with.iter().map(|f| f.path.as_str()).filter(|p| p.contains(&tag)).collect();
        println!("LEFT OUT gate {}: {} files of its own staged with it, {} without", g.id, mine.len(), without.iter().filter(|f| f.path.contains(&tag)).count());
        assert!(!mine.is_empty() && !without.iter().any(|f| f.path.contains(&tag)));
        assert!(without.len() < with.len());
    }

    #[test]
    fn bug_adult_behind_closed_door_with_enemy_souls_leaves_out_market_exit_gate() {
        let mut s: Settings = Settings::default();
        s.set(GATES, Value::Bool(true)).unwrap();
        s.set(crate::start_age::SETTING, Value::s("adult")).unwrap();
        s.set(crate::door_gate::SETTING, Value::s(crate::door_gate::SONG_ONLY)).unwrap();
        s.set(crate::enemy_souls::SETTING, Value::Bool(true)).unwrap();
        let mut bad: Vec<String> = Vec::new();
        let o: Opts = read(&s, &mut bad);
        assert!(bad.is_empty() && o.market_open);
        assert!(o.gate_list().iter().all(|g| g.id != gates::MARKET_EXIT));
        assert!(o.notes().iter().any(|n| n.contains("ruined Market south entrance gate")));
        s.set(crate::door_gate::SETTING, Value::s(crate::door_gate::OPEN)).unwrap();
        let open: Opts = read(&s, &mut bad);
        assert!(!open.market_open && open.gate_list().iter().any(|g| g.id == gates::MARKET_EXIT));
    }

    #[test]
    fn a_broken_gate_or_shop_setting_is_reported_and_skips_the_gate() {
        let mut bad: Vec<String> = Vec::new();
        assert_eq!(chosen(Ok("open"), &mut bad), Some("open"));
        assert!(bad.is_empty());
        assert_eq!(chosen(Err(Error::Msg("open_forest is gone".to_string())), &mut bad), None);
        assert_eq!(bad, vec!["open_forest is gone".to_string()]);
        let mut s: Settings = Settings::default();
        s.set(NO_AMMO, Value::Bool(true)).unwrap();
        let plain: Opts = read(&s, &mut bad);
        assert!(!plain.shops && !plain.notes()[0].contains("Shopsanity"));
        s.set(crate::shops::plan::SETTING, Value::s("deals_2")).unwrap();
        let shop: Opts = read(&s, &mut bad);
        assert!(shop.shops && shop.notes().len() == 1 && shop.notes()[0].contains("Shopsanity is on"));
    }

    #[test]
    fn each_setting_is_read_and_survives_the_settings_string() {
        let mut s: Settings = Settings::default();
        s.set(HEALTH, Value::Int(250)).unwrap();
        s.set(DAMAGE, Value::Int(50)).unwrap();
        s.set(SPEED, Value::Int(200)).unwrap();
        for id in [NO_HEARTS, NO_FAIRIES, NO_AMMO, LOSE_HEART, NO_BOTTLES, NO_TARGET, NO_DUPES, RESPAWN, MINIBOSSES, REGEN, MINIONS, FAIRY_HELPS, BACKUP, GATES, CUCCO, SPAWN_COMBO, BOWLING, TALON, MEGA_LIKE, FUSES] {
            s.set(id, Value::Bool(true)).unwrap();
        }
        s.set(EXTRA_HAZARDS, Value::Int(50)).unwrap();
        s.set(RANDOMIZER, Value::s("ground")).unwrap();
        s.set(MORE, Value::Int(150)).unwrap();
        let back: Settings = Settings::decode(&s.encode().unwrap()).unwrap().settings;
        let mut bad: Vec<String> = Vec::new();
        let o: Opts = read(&back, &mut bad);
        assert!(bad.is_empty());
        assert_eq!(o, Opts { health: 250, damage: 50, speed: 200, no_hearts: true, no_fairies: true, no_ammo: true, lose_heart: true, no_bottles: true, no_target: true, no_dupes: true, extra: 50, respawn: true, minibosses: true, regen: true, minions: true, fairy_helps: true, backup: true, gates: true, encounters: true, cucco: true, bowling: true, talon: true, extra_hazards: 50, spawn_combo: true, mix: swap_mix::Mix::PureRandom, fuses: true, mega_like: true, ..Opts::default() });
        assert!(o.any() && o.packs());
        let want_notes: usize = 30 + usize::from(o.gate_list().iter().any(|g| g.target.chest().is_some()));
        assert_eq!(o.notes().len(), want_notes);
        assert_eq!(o.notes().iter().collect::<std::collections::BTreeSet<&String>>().len(), o.notes().len());
        assert!(o.notes().iter().any(|n| n.contains("More enemies at 1.5x:")));
        assert!(Opts { extra: 100, ..Opts::default() }.any() && !Opts { extra: 100, ..Opts::default() }.packs());
        assert!(s.set(MORE, Value::Int(1050)).is_err() || s.clone().finish().is_err());
        assert!(o.notes().iter().any(|n| n.contains("Queen Gohma (Stalfos)") && n.contains("Phantom Ganon (weak Stalfos)") && n.contains("Played with")));
        assert!(o.notes().iter().any(|n| n == minions::NOTE));
        assert!(o.notes().iter().any(|n| n == ambush::NOTE));
        assert!(o.notes()[0].contains("2.5 times"));
        assert!(o.notes()[1].contains("0.5 times"));
        assert!(o.notes()[2].contains("2 times"));
        assert!(s.set(HEALTH, Value::Int(24)).is_err() || s.clone().finish().is_err());
        let mut t: Settings = Settings::default();
        assert!(t.set(SPEED, Value::Int(74)).is_err() || t.finish().is_err());
    }

    fn entry(name: &str, items: Vec<(&str, Node)>) -> Entry {
        let y: Byml = Byml { root: Node::Map(items.into_iter().map(|(k, v)| (k.to_string(), v)).collect()), version: 7, big: false };
        Entry { name: name.to_string(), data: y.write().unwrap() }
    }

    fn max_life(es: &[Entry], name: &str) -> Option<Node> {
        Byml::parse(&sarc::get(es, name)?.data).ok()?.root.get("MaxLife").cloned()
    }

    #[test]
    fn a_pack_only_changes_its_enemy_files() {
        let foe: &str = "Life/LifeParameters/Enemy_Stalfos.game__life__LifeParameters.bgyml";
        let hero: &str = "Life/LifeParameters/Player.game__life__LifeParameters.bgyml";
        let es: Vec<Entry> = vec![entry(foe, vec![("MaxLife", Node::I32(18))]), entry(hero, vec![("MaxLife", Node::I32(12))])];
        let raw: Vec<u8> = sarc::write(&es).unwrap();
        assert!(edit_pack(&raw, &Opts::default()).unwrap().is_none());
        assert!(edit_pack(&raw, &Opts { damage: 300, speed: 150, no_hearts: true, ..Opts::default() }).unwrap().is_none());
        let out: Vec<Entry> = sarc::parse(&edit_pack(&raw, &Opts { health: 300, ..Opts::default() }).unwrap().unwrap()).unwrap();
        assert_eq!(max_life(&out, foe), Some(Node::I32(54)));
        assert_eq!(max_life(&out, hero), Some(Node::I32(12)));
    }

    #[test]
    fn boss_and_miniboss_speeds_are_left_alone() {
        let foe_m: &str = "BSA/MovementParam/Enemy_Stalfos.game__bsa__MovementParam.bgyml";
        let boss_m: &str = "BSA/MovementParam/Enemy_DungeonBoss_Gohma.game__bsa__MovementParam.bgyml";
        let mini_m: &str = "BSA/MovementParam/Enemy_MiddleBoss_DarkLink.game__bsa__MovementParam.bgyml";
        for boss in ["Enemy_KotakeKoumeBattleManager", "Enemy_PhantomGanonHorse"] {
            assert_eq!(combat_stats(boss, &Opts { speed: 200, ..Opts::default() }).speed, NORMAL);
        }
        let twin_m: &str = "BSA/MovementParam/Enemy_KotakeKoumeBattleManager.game__bsa__MovementParam.bgyml";
        let boss_p: &str = "GameBalance/AttackInterval/Enemy_DungeonBoss_Ganon.game__gamebalance__AttackInterval.bgyml";
        let mini_p: &str = "GameBalance/AttackInterval/Enemy_MiddleBoss_DarkLink_Berserk.game__gamebalance__AttackInterval.bgyml";
        let es: Vec<Entry> = vec![
            entry(foe_m, vec![("RunSpeed", Node::F32(6.0))]),
            entry(boss_m, vec![("RunSpeed", Node::F32(6.0))]),
            entry(mini_m, vec![("RunSpeed", Node::F32(6.0))]),
            entry(twin_m, vec![("RunSpeed", Node::F32(6.0))]),
            entry(boss_p, vec![("LongIntervalMax", Node::F32(240.0))]),
            entry(mini_p, vec![("LongIntervalMax", Node::F32(240.0))]),
        ];
        let raw: Vec<u8> = sarc::write(&es).unwrap();
        let out: Vec<Entry> = sarc::parse(&edit_pack(&raw, &Opts { speed: 200, ..Opts::default() }).unwrap().unwrap()).unwrap();
        let f32_of = |list: &[Entry], name: &str, key: &str| -> Option<f32> {
            match Byml::parse(&sarc::get(list, name)?.data).ok()?.root.get(key) {
                Some(Node::F32(v)) => Some(*v),
                _ => None,
            }
        };
        assert_eq!(f32_of(&out, foe_m, "RunSpeed"), Some(12.0));
        for untouched in [boss_m, mini_m, twin_m] {
            assert_eq!(f32_of(&out, untouched, "RunSpeed"), Some(6.0), "{untouched}");
        }
        for untouched in [boss_p, mini_p] {
            assert_eq!(f32_of(&out, untouched, "LongIntervalMax"), Some(240.0), "{untouched}");
        }
        let boss_only: Vec<u8> = sarc::write(&es[1..]).unwrap();
        assert!(edit_pack(&boss_only, &Opts { speed: 200, ..Opts::default() }).unwrap().is_none());
    }

    fn up(y: &Byml) -> Option<&str> {
        y.root.get("$parent")?.as_str()?.rsplit('/').next()?.strip_suffix(".game__attention__ClientParam.gyml")
    }

    fn field(es: &[Entry], stem: &str, key: &str) -> Option<u32> {
        let y: Byml = Byml::parse(&sarc::get(es, &format!("{}{stem}{}", target::DIR, target::EXT))?.data).ok()?;
        if let Some(Node::U32(v)) = y.root.get(key) {
            return Some(*v);
        }
        field(es, up(&y)?, key)
    }

    fn origin(es: &[Entry], stem: &str) -> Option<String> {
        let y: Byml = Byml::parse(&sarc::get(es, &format!("{}{stem}{}", target::DIR, target::EXT))?.data).ok()?;
        if y.root.get(target::KIND).is_some() {
            return Some(stem.to_string());
        }
        origin(es, up(&y)?)
    }

    fn kind(es: &[Entry], stem: &str) -> Option<u32> {
        field(es, stem, target::KIND)
    }

    fn action(es: &[Entry], stem: &str) -> Option<u32> {
        field(es, stem, target::ACTION)
    }

    fn client(stem: &str, kind: &str, action: &str) -> Entry {
        entry(&format!("{}{stem}{}", target::DIR, target::EXT), vec![(target::ACTION, Node::U32(target::hash(action))), (target::KIND, Node::U32(target::hash(kind)))])
    }

    #[test]
    fn no_targeting_only_changes_enemy_lock_on_clients() {
        let child: Entry = entry(&format!("{}Enemy_Stalfos_LockOn{}", target::DIR, target::EXT), vec![("$parent", Node::Str("Work/Attention/ClientParam/EnemyCommon_LockOn.game__attention__ClientParam.gyml".to_string()))]);
        let es: Vec<Entry> = vec![
            client("EnemyCommon_LockOn", "LockOn", "None"),
            child,
            client("EnemyCommon_AutoAim", "AutoAim", "None"),
            client("NpcStandard_LockOn", "LockOn", "Talk"),
            client("Object_M_LockOn", "LockOn", "None"),
            client("Enemy_Scrub_Business_LockOn_EventOn", "LockOn", "Talk"),
        ];
        let raw: Vec<u8> = sarc::write(&es).unwrap();
        assert!(edit_pack(&raw, &Opts { health: 300, no_hearts: true, ..Opts::default() }).unwrap().is_none());
        let out: Vec<u8> = edit_pack(&raw, &Opts { no_target: true, ..Opts::default() }).unwrap().unwrap();
        assert_eq!(out.len(), raw.len());
        let got: Vec<Entry> = sarc::parse(&out).unwrap();
        let look: Option<u32> = Some(target::hash(target::LOOK_ONLY));
        let lock: Option<u32> = Some(target::hash(target::LOCK_ON));
        assert_eq!(kind(&got, "EnemyCommon_LockOn"), look);
        assert_eq!(kind(&got, "Enemy_Stalfos_LockOn"), look);
        assert_eq!(kind(&got, "NpcStandard_LockOn"), lock);
        assert_eq!(kind(&got, "Object_M_LockOn"), lock);
        assert_eq!(kind(&got, "Enemy_Scrub_Business_LockOn_EventOn"), lock);
        let same: usize = got.iter().filter(|x| sarc::get(&es, &x.name).is_some_and(|y| y.data == x.data)).count();
        assert_eq!(same, es.len() - 1);
    }

    fn dump() -> Option<std::path::PathBuf> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::env_os().map(std::path::PathBuf::from)?;
        if p.is_dir() { Some(p) } else { None }
    }

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    #[test]
    fn combat_sliders_round_trip_and_edit_only_their_actor_groups() {
        let mut settings = Settings::default();
        for (id, value) in [
            (MINIBOSS_HEALTH, 200), (MINIBOSS_DAMAGE, 200), (MINIBOSS_SPEED, 200),
            (BOSS_HEALTH, 50), (BOSS_DAMAGE, 50), (BOSS_SPEED, 80),
        ] {
            settings.set(id, Value::Int(value)).unwrap();
        }
        let back = Settings::decode(&settings.encode().unwrap()).unwrap().settings;
        let mut bad = Vec::new();
        let o = read(&back, &mut bad);
        assert!(bad.is_empty());
        assert!(o.packs());

        // Both encounter groups can share an archive with ordinary actors and player projectiles.
        let mini = "Enemy_MiddleBoss_DarkLink";
        let boss = "Enemy_DungeonBoss_Dodongo";
        let life = |stem| entry(&format!("{}{stem}{}", stats::LIFE_DIR, stats::LIFE_EXT), vec![("MaxLife", Node::I32(20))]);
        let attack = |stem| entry(&format!("{}{stem}{}", stats::ATTACK_DIR, stats::ATTACK_EXT), vec![("BaseAttackPower", Node::I32(20))]);
        let movement = |stem| entry(&format!("{}{stem}{}", stats::MOVE_DIR, stats::MOVE_EXT), vec![("WalkSpeed", Node::F32(10.0))]);
        let pace = |stem| entry(&format!("{}{stem}{}", stats::PACE_DIR, stats::PACE_EXT), vec![("AttackInterval", Node::F32(8.0))]);
        let check = |e: Entry, field: &str, value: Node| {
            let patched = edit_entry(&e, &o).unwrap().unwrap();
            assert_eq!(Byml::parse(&patched).unwrap().root.get(field), Some(&value), "{}", e.name);
        };
        check(life(mini), "MaxLife", Node::I32(40));
        check(life(boss), "MaxLife", Node::I32(10));
        check(attack("Enemy_DeadHand"), "BaseAttackPower", Node::I32(40));
        check(attack("Twinrova_Bullet_IceBeam"), "BaseAttackPower", Node::I32(10));
        check(movement(mini), "WalkSpeed", Node::F32(20.0));
        check(movement(boss), "WalkSpeed", Node::F32(8.0));
        check(pace(mini), "AttackInterval", Node::F32(4.0));
        check(pace(boss), "AttackInterval", Node::F32(10.0));
        for e in [life("Enemy_Stalfos"), attack("Twinrova_Bullet_IceBeam_MirrorShieldReflect")] {
            assert!(edit_entry(&e, &o).unwrap().is_none(), "{}", e.name);
        }

        // An ordinary-enemy slider leaves both encounter groups alone when their sliders are at 1x.
        let ordinary = Opts { health: 200, ..Opts::default() };
        for e in [life(mini), life(boss)] {
            assert!(edit_entry(&e, &ordinary).unwrap().is_none(), "{}", e.name);
        }

        let patched = edit_entry(&life(boss), &Opts { one_hit: true, ..o }).unwrap().unwrap();
        assert_eq!(Byml::parse(&patched).unwrap().root.get("MaxLife"), Some(&Node::I32(1)));
    }

    #[test]
    fn insta_kill_is_read_noted_and_survives_the_settings_string() {
        let mut s: Settings = Settings::default();
        s.set(HEALTH, Value::Int(stats::INSTA_KILL)).unwrap();
        let back: Settings = Settings::decode(&s.encode().unwrap()).unwrap().settings;
        let mut bad: Vec<String> = Vec::new();
        let o: Opts = read(&back, &mut bad);
        assert!(bad.is_empty());
        assert_eq!(o.health, stats::INSTA_KILL);
        assert!(o.any() && o.packs() && o.notes().len() == 1 && o.notes()[0].contains("1 health"));
        let mut t: Settings = Settings::default();
        assert!(t.set(HEALTH, Value::Int(24)).is_err() || t.finish().is_err());
        let mut u: Settings = Settings::default();
        u.set(HEALTH, Value::Int(40)).unwrap();
        let mut bad: Vec<String> = Vec::new();
        read(&u, &mut bad);
        assert_eq!(bad.len(), 1);
    }

    #[test]
    fn insta_kill_leaves_every_enemy_in_the_game_with_one_health_except_scripted_and_empty_values() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        // Exercise the same health rule across all three independently configured groups.
        let instant = CombatStats { health: stats::INSTA_KILL, ..CombatStats::default() };
        let o: Opts = Opts { health: stats::INSTA_KILL, miniboss_stats: instant, boss_stats: instant, ..Opts::default() };
        let outs: Vec<Out> = stage(&mut rf, &o, &none, "seed").unwrap();
        let mut ones: usize = 0;
        let mut kept: Vec<String> = Vec::new();
        for x in outs.iter().filter(|x| x.path.ends_with(".pack.zs")) {
            let now: Vec<Entry> = sarc::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap();
            let was: Vec<Entry> = sarc::parse(&rf.read_zs(&x.path).unwrap()).unwrap();
            for e in now.iter() {
                let Some(s) = stats::stem(&e.name, stats::LIFE_DIR, stats::LIFE_EXT) else {
                    continue;
                };
                if !stats::is_enemy(s) {
                    continue;
                }
                let Some(Node::I32(a)) = max_life(&was, &e.name) else {
                    continue;
                };
                let Some(Node::I32(b)) = max_life(&now, &e.name) else {
                    continue;
                };
                if a > 0 && a < stats::SCRIPTED_LIFE {
                    assert_eq!(b, 1, "{} in {}", e.name, x.path);
                    ones += 1;
                    if s.contains("Boss") {
                        kept.push(format!("{s}:{a}->1"));
                    }
                } else {
                    assert_eq!(a, b);
                    kept.push(format!("{s}={a}"));
                }
            }
        }
        eprintln!("insta-kill: {ones} life files set to 1, kept: {kept:?}");
        assert!(ones > 80);
    }

    #[test]
    fn the_damage_taken_setting_is_read_and_survives_the_settings_string() {
        let mut s: Settings = Settings::default();
        s.set(HURT, Value::s("normal")).unwrap();
        assert_eq!(s.encode().unwrap(), Settings::default().encode().unwrap());
        for (id, h) in [("double", hurt::Hurt::Double), ("quadruple", hurt::Hurt::Quadruple), ("one_hit", hurt::Hurt::OneHit), ("god", hurt::Hurt::God)] {
            s.set(HURT, Value::s(id)).unwrap();
            let back: Settings = Settings::decode(&s.encode().unwrap()).unwrap().settings;
            let mut bad: Vec<String> = Vec::new();
            let o: Opts = read(&back, &mut bad);
            assert!(bad.is_empty());
            assert_eq!(o, Opts { hurt: h, ..Opts::default() });
            assert!(o.any() && o.packs() && o.notes().len() == 1);
        }
    }

    #[test]
    fn one_hit_kills_changes_the_players_damage_file_and_the_grab_files_in_the_game() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        assert!(stage(&mut rf, &Opts::default(), &none, "seed").unwrap().is_empty());
        let o: Opts = Opts { hurt: hurt::Hurt::OneHit, ..Opts::default() };
        let outs: Vec<Out> = stage(&mut rf, &o, &none, "seed").unwrap();
        for p in ["Pack/Actor/Player_Base.pack.zs", "Pack/Actor/Player_Child.pack.zs", "Pack/Actor/Player_Adult.pack.zs"] {
            let out: &Out = outs.iter().find(|x| x.path == p).unwrap_or_else(|| panic!("{p} was not staged"));
            let es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&out.z).unwrap()).unwrap();
            let old: Vec<Entry> = sarc::parse(&rf.read_zs(p).unwrap()).unwrap();
            let raw: &[u8] = &sarc::get(&es, hurt::FILE).unwrap().data;
            let was: &[u8] = &sarc::get(&old, hurt::FILE).unwrap().data;
            assert_eq!(raw.len(), was.len());
            let d: lottery::Doc = lottery::Doc::open(raw).unwrap();
            let top: Vec<(String, lottery::Slot)> = d.map(d.root().unwrap()).unwrap();
            let ext: Vec<(String, lottery::Slot)> = d.map(lottery::find(&top, hurt::EXTERNAL).unwrap()).unwrap();
            let rates: Vec<(u32, lottery::Slot)> = d.hash(lottery::find(&ext, hurt::RATES).unwrap()).unwrap();
            assert_eq!(rates.len(), 19);
            assert!(rates.iter().all(|r| f32::from_bits(r.1.val) == hurt::KILL_RATE));
            let int: Vec<(String, lottery::Slot)> = d.map(lottery::find(&top, hurt::INTERNAL).unwrap()).unwrap();
            let fall: Vec<(String, lottery::Slot)> = d.map(lottery::find(&int, hurt::FALL).unwrap()).unwrap();
            assert_eq!(lottery::find(&fall, hurt::FALL_MIN).unwrap().val as i32, hurt::KILL_INT);
            let lava: Vec<(String, lottery::Slot)> = d.map(lottery::find(&int, "LavaDamageParameters").unwrap()).unwrap();
            assert_eq!(lottery::find(&lava, "Damage").unwrap().val as i32, hurt::KILL_INT);
            assert_eq!(lottery::find(&lava, "ContinuousDamage").unwrap().val, 0);
        }
        let mut grabber = |p: &str, stem: &str| -> Option<Node> {
            let out: &Out = outs.iter().find(|x| x.path == p)?;
            let es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&out.z).unwrap()).unwrap();
            let e: &Entry = sarc::get(&es, &format!("{}{stem}{}", hurt::GRAB_DIR, hurt::GRAB_EXT))?;
            Byml::parse(&e.data).unwrap().root.get(hurt::GRAB_KEY).cloned()
        };
        for (p, stem) in [("Pack/Actor/Enemy_ReDead.pack.zs", "Enemy_ReDead"), ("Pack/Actor/Enemy_LikeLike.pack.zs", "Enemy_LikeLike"), ("Pack/Actor/Enemy_DeadHand_Hand.pack.zs", "Enemy_DeadHand_Hand"), ("Pack/Actor/Enemy_Floormaster_Little.pack.zs", "Enemy_Floormaster_Little")] {
            assert_eq!(grabber(p, stem), Some(Node::I32(hurt::KILL_INT)), "{stem}");
        }
        assert_eq!(grabber("Pack/Actor/Enemy_Wallmaster.pack.zs", "Enemy_Wallmaster"), None);
        assert_eq!(o.notes(), vec![hurt::note(hurt::Hurt::OneHit)]);
    }

    #[test]
    fn enemy_damage_scales_grabs_and_stacks_with_damage_taken_in_the_game() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let grabber = |rf: &mut Romfs, outs: &[Out], p: &str, stem: &str| -> Option<Node> {
            let out: &Out = outs.iter().find(|x| x.path == p)?;
            let es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&out.z).unwrap()).unwrap();
            let e: &Entry = sarc::get(&es, &format!("{}{stem}{}", hurt::GRAB_DIR, hurt::GRAB_EXT))?;
            Byml::parse(&e.data).unwrap().root.get(hurt::GRAB_KEY).cloned()
        };
        let double: Opts = Opts { damage: 200, miniboss_stats: CombatStats { damage: 200, ..Default::default() }, ..Opts::default() };
        let outs: Vec<Out> = stage(&mut rf, &double, &none, "seed").unwrap();
        for (p, stem, expected) in [
            ("Pack/Actor/Enemy_ReDead.pack.zs", "Enemy_ReDead", 4),
            ("Pack/Actor/Enemy_LikeLike.pack.zs", "Enemy_LikeLike", 4),
            ("Pack/Actor/Enemy_DeadHand_Hand.pack.zs", "Enemy_DeadHand_Hand", 2),
            ("Pack/Actor/Enemy_Floormaster_Little.pack.zs", "Enemy_Floormaster_Little", 2),
        ] {
            assert_eq!(grabber(&mut rf, &outs, p, stem), Some(Node::I32(expected)), "{stem}");
        }
        let wall: &str = "Pack/Actor/Enemy_Wallmaster.pack.zs";
        let wall_file: String = format!("{}Enemy_Wallmaster{}", hurt::GRAB_DIR, hurt::GRAB_EXT);
        let wall_old: Vec<Entry> = sarc::parse(&rf.read_zs(wall).unwrap()).unwrap();
        let wall_was: Vec<u8> = sarc::get(&wall_old, &wall_file).unwrap().data.clone();
        assert_eq!(grabber(&mut rf, &outs, wall, "Enemy_Wallmaster"), Some(Node::I32(0)));
        let wall_out: &Out = outs.iter().find(|x| x.path == wall).unwrap();
        let wall_now: Vec<Entry> = sarc::parse(&rf.zs.decompress(&wall_out.z).unwrap()).unwrap();
        assert_eq!(sarc::get(&wall_now, &wall_file).unwrap().data, wall_was);
        assert!(double.notes()[0].contains("Ordinary enemies and their projectiles and grabs hit 2 times as hard."));
        let half: Vec<Out> = stage(&mut rf, &Opts { miniboss_stats: CombatStats { damage: 50, ..Default::default() }, ..Opts::default() }, &none, "seed").unwrap();
        assert_eq!(grabber(&mut rf, &half, "Pack/Actor/Enemy_DeadHand_Hand.pack.zs", "Enemy_DeadHand_Hand"), Some(Node::I32(1)));
        let stacked: Vec<Out> = stage(&mut rf, &Opts { damage: 200, hurt: hurt::Hurt::Double, ..Opts::default() }, &none, "seed").unwrap();
        assert_eq!(grabber(&mut rf, &stacked, "Pack/Actor/Enemy_ReDead.pack.zs", "Enemy_ReDead"), Some(Node::I32(8)));
    }

    #[test]
    fn the_game_files_scale_enemy_speed() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let stalfos: &str = "Pack/Actor/Enemy_Stalfos.pack.zs";
        let stalfos_mov: &str = "BSA/MovementParam/Enemy_Stalfos.game__bsa__MovementParam.bgyml";
        let stalfos_pace: &str = "GameBalance/AttackInterval/Enemy_Stalfos.game__gamebalance__AttackInterval.bgyml";
        let default_pace: &str = "GameBalance/AttackInterval/Default.game__gamebalance__AttackInterval.bgyml";
        let stalfos_was: Vec<Entry> = sarc::parse(&rf.read_zs(stalfos).unwrap()).unwrap();
        let mov_was: Byml = Byml::parse(&sarc::get(&stalfos_was, stalfos_mov).unwrap().data).unwrap();
        let pace_was: Byml = Byml::parse(&sarc::get(&stalfos_was, stalfos_pace).unwrap().data).unwrap();
        let def_was: Vec<u8> = sarc::get(&stalfos_was, default_pace).unwrap().data.clone();
        let Some(Node::F32(run_was)) = mov_was.root.get("RunSpeed") else { panic!() };
        let Some(Node::F32(rot_was)) = mov_was.root.get("DashRotateSpeed") else { panic!() };
        let Node::Map(pace_map_was) = &pace_was.root else { panic!() };
        let excluded: [&str; 7] = [
            "Pack/Actor/Enemy_DungeonBoss_Gohma.pack.zs",
            "Pack/Actor/Enemy_DungeonBoss_Ganon.pack.zs",
            "Pack/Actor/Enemy_DungeonBoss_Ganondorf.pack.zs",
            "Pack/Actor/Enemy_DungeonBoss_PhantomGanon.pack.zs",
            "Pack/Actor/Enemy_DungeonBoss_Twinrova.pack.zs",
            "Pack/Actor/Enemy_MiddleBoss_DarkLink.pack.zs",
            "Pack/Actor/Enemy_MiddleBoss_FlareDancer.pack.zs",
        ];
        for pct in [200_i64, 75_i64] {
            let f: f32 = pct as f32 / 100.0;
            let o: Opts = Opts { speed: pct, ..Opts::default() };
            let outs: Vec<Out> = stage(&mut rf, &o, &none, "seed").unwrap();
            assert!(!outs.is_empty());
            for x in &outs {
                assert_eq!(x.new, x.old, "{} changed size at speed {pct}", x.path);
            }
            let out_stalfos: &Out = outs.iter().find(|x| x.path == stalfos).unwrap();
            let stalfos_now: Vec<Entry> = sarc::parse(&rf.zs.decompress(&out_stalfos.z).unwrap()).unwrap();
            let mov_now: Byml = Byml::parse(&sarc::get(&stalfos_now, stalfos_mov).unwrap().data).unwrap();
            let pace_now: Byml = Byml::parse(&sarc::get(&stalfos_now, stalfos_pace).unwrap().data).unwrap();
            assert_eq!(mov_now.root.get("RunSpeed"), Some(&Node::F32(*run_was * f)), "speed {pct}");
            assert_eq!(mov_now.root.get("DashRotateSpeed"), Some(&Node::F32(*rot_was)), "speed {pct}");
            let mut intervals: usize = 0;
            for (k, v) in pace_map_was {
                if k.contains("Interval")
                    && let Node::F32(base) = v
                {
                    assert_eq!(pace_now.root.get(k.as_str()), Some(&Node::F32(*base / f)), "{k} at speed {pct}");
                    intervals += 1;
                }
            }
            assert!(intervals > 0);
            assert_eq!(sarc::get(&stalfos_now, default_pace).unwrap().data, def_was, "speed {pct}");
            for p in excluded {
                assert!(!outs.iter().any(|x| x.path == p), "{p} staged at speed {pct}");
            }
            for x in outs.iter().filter(|x| x.path.ends_with(".pack.zs")) {
                let was: Vec<Entry> = sarc::parse(&rf.read_zs(&x.path).unwrap()).unwrap();
                let now: Vec<Entry> = sarc::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap();
                for e in &now {
                    let boss_mov: bool = stats::stem(&e.name, stats::MOVE_DIR, stats::MOVE_EXT).is_some_and(|stem| stem.contains("BattleManager") || combat_stats(stem, &o).speed == NORMAL);
                    let boss_pace: bool = stats::stem(&e.name, stats::PACE_DIR, stats::PACE_EXT).is_some_and(|stem| stem.contains("BattleManager") || combat_stats(stem, &o).speed == NORMAL);
                    if boss_mov || boss_pace {
                        assert_eq!(e.data, sarc::get(&was, &e.name).unwrap().data, "{} in {} changed at speed {pct}", e.name, x.path);
                    }
                }
            }
        }
        assert_eq!(Opts { speed: 200, ..Opts::default() }.notes(), vec!["Ordinary enemies are set to move and attack 2 times as fast. Experimental: scripted actions can ignore this setting."]);
        assert!(Opts { speed: 75, ..Opts::default() }.notes()[0].contains("0.75 times"));
    }

    #[test]
    fn god_mode_zeroes_the_players_damage_file_in_the_game() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let o: Opts = Opts { hurt: hurt::Hurt::God, ..Opts::default() };
        let outs: Vec<Out> = stage(&mut rf, &o, &none, "seed").unwrap();
        for p in ["Pack/Actor/Player_Base.pack.zs", "Pack/Actor/Player_Child.pack.zs", "Pack/Actor/Player_Adult.pack.zs"] {
            let out: &Out = outs.iter().find(|x| x.path == p).unwrap_or_else(|| panic!("{p} was not staged"));
            let es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&out.z).unwrap()).unwrap();
            let old: Vec<Entry> = sarc::parse(&rf.read_zs(p).unwrap()).unwrap();
            let raw: &[u8] = &sarc::get(&es, hurt::FILE).unwrap().data;
            let was: &[u8] = &sarc::get(&old, hurt::FILE).unwrap().data;
            let d: lottery::Doc = lottery::Doc::open(raw).unwrap();
            let w: lottery::Doc = lottery::Doc::open(was).unwrap();
            let top: Vec<(String, lottery::Slot)> = d.map(d.root().unwrap()).unwrap();
            let wtop: Vec<(String, lottery::Slot)> = w.map(w.root().unwrap()).unwrap();
            let ext: Vec<(String, lottery::Slot)> = d.map(lottery::find(&top, hurt::EXTERNAL).unwrap()).unwrap();
            let rates: Vec<(u32, lottery::Slot)> = d.hash(lottery::find(&ext, hurt::RATES).unwrap()).unwrap();
            assert!(rates.iter().all(|r| f32::from_bits(r.1.val) == 0.0));
            let int: Vec<(String, lottery::Slot)> = d.map(lottery::find(&top, hurt::INTERNAL).unwrap()).unwrap();
            let wint: Vec<(String, lottery::Slot)> = w.map(lottery::find(&wtop, hurt::INTERNAL).unwrap()).unwrap();
            let mut left: Vec<String> = Vec::new();
            for (g, s) in int.iter() {
                let ws: Vec<(String, lottery::Slot)> = w.map(lottery::find(&wint, g).unwrap()).unwrap();
                for (k, v) in d.map(*s).unwrap() {
                    assert!(lottery::find(&ws, &k).is_some());
                    if hurt::FLAT.contains(&k.as_str()) || k == hurt::FALL_MIN || hurt::FALL_RATES.contains(&k.as_str()) {
                        assert_eq!(v.val, 0, "{g}.{k}");
                    } else if v.val != 0 {
                        left.push(format!("{g}.{k}={:#x}", v.val));
                    }
                }
            }
            if p.ends_with("Base.pack.zs") {
                eprintln!("god mode: internal values left as they were: {left:?}");
            }
        }
        assert_eq!(o.notes(), vec![hurt::note(hurt::Hurt::God)]);
    }

    #[test]
    fn the_bowling_option_stages_one_pack_and_off_stages_nothing() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        assert!(stage(&mut rf, &Opts::default(), &none, "seed").unwrap().is_empty());
        let only: Vec<Out> = stage(&mut rf, &Opts { bowling: true, ..Opts::default() }, &none, "seed").unwrap();
        assert_eq!(only.len(), 2);
        assert_eq!(only[0].path, bowling::PACK);
        assert_eq!(only[1].path, bowling::PACK_B);
        assert!(Opts { bowling: true, ..Opts::default() }.any());
        assert_eq!(Opts { bowling: true, ..Opts::default() }.notes(), vec![bowling::NOTE.to_string()]);
    }

    #[test]
    fn the_game_files_take_every_option() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        // Exercise all three groups while checking how their edits compose with other options.
        let combat = CombatStats { health: 200, damage: 150, speed: 150 };
        let o: Opts = Opts { miniboss_stats: combat, boss_stats: combat, health: combat.health, damage: combat.damage, speed: combat.speed, no_hearts: true, no_fairies: true, no_ammo: true, lose_heart: true, no_bottles: true, no_target: true, no_dupes: true, extra: 100, respawn: true, minibosses: true, regen: true, minions: true, fairy_helps: true, backup: true, gates: true, encounters: true, cucco: true, bowling: true, ..Opts::default() };
        let mut notes: Vec<String> = Vec::new();
        let outs: Vec<Out> = stage_noted(&mut rf, &o, &none, "seed", &mut notes).unwrap();
        assert!(notes.iter().any(|n| n.starts_with("More enemies: ") && n.ends_with(" extra enemies placed.")), "{notes:?}");
        assert!(!notes.iter().any(|n| n.contains("actor limit")), "{notes:?}");
        let at = |p: &str| -> &Out { outs.iter().find(|x| x.path == p).unwrap_or_else(|| panic!("{p} was not staged")) };
        for f in [fairy::ACTOR_INFO, fairy::GLOBAL, flows::GOSSIP_FILE, flows::OVER_FILE, flows::BOOT_FILE, drops::FOLIAGE, lottery::FILE, regen::GLOBAL, regen::ACTOR_INFO, "Pack/Actor/Enemy_Stalfos.pack.zs", "Pack/Actor/Enemy_Keese.pack.zs"] {
            at(f);
        }
        for (f, _) in flows::BOTTLE_FLOWS {
            at(f);
        }
        for f in [dupes::CATCH_FILE, dupes::GIVE_FILE, dupes::SHOP_FILE] {
            at(f);
        }
        let added = |rf: &mut Romfs, p: &str| -> usize {
            let b: crate::bfevfl::Bf = crate::bfevfl::Bf::parse(&rf.zs.decompress(&at(p).z).unwrap()).unwrap();
            b.flows.iter().flat_map(|f| f.events.iter()).filter(|e| e.name.starts_with(dupes::MARK)).count()
        };
        assert_eq!(added(&mut rf, dupes::CATCH_FILE), 8 * dupes::CATCH_ENTRIES.len());
        assert_eq!(added(&mut rf, dupes::GIVE_FILE), 6 * dupes::GIVE_ENTRIES.len());
        assert_eq!(added(&mut rf, dupes::SHOP_FILE), 2 * dupes::GOODS.len(), "the shop asks for an empty bottle in one place");
        assert_eq!(dupes::SELLERS.map(|(f, _, _)| added(&mut rf, f)), [3, 1]);
        for f in respawn::files() {
            at(&f);
        }
        let only: Vec<Out> = stage(&mut rf, &Opts { respawn: true, ..Opts::default() }, &none, "seed").unwrap();
        assert_eq!(only.len(), respawn::TABLES.len());
        assert!(only.iter().all(|x| x.path.starts_with(respawn::DIR) && x.new > x.old && x.z == respawn::always(&rf.read(&x.path).unwrap()).unwrap()));
        for m in ambush::MAPS {
            at(&ambush::file(m, "Static"));
        }
        for f in surprises::drop_packs(&rf).unwrap() {
            at(&f);
        }
        for f in cucco::packs(&rf).unwrap() {
            at(&f);
        }
        at(bowling::PACK);
        at(bowling::PACK_B);
        assert!(fairy_cutscene::PLAYER_PACKS.iter().all(|p| outs.iter().any(|x| x.path == *p)), "the fairy cutscene patches all three player packs");
        let plain: Vec<Out> = stage(&mut rf, &Opts { health: 200, damage: 150, speed: 150, no_hearts: true, no_ammo: true, no_target: true, ..Opts::default() }, &none, "seed").unwrap();
        for x in plain.iter().filter(|x| x.path.ends_with(".pack.zs")) {
            if x.new > x.old {
                let was: Vec<Entry> = sarc::parse(&rf.read_zs(&x.path).unwrap()).unwrap();
                let now: Vec<Entry> = sarc::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap();
                let mut grab_added: bool = false;
                for e in &now {
                    let old: usize = sarc::get(&was, &e.name).map_or(0, |w| w.data.len());
                    if e.data.len() > old {
                        let ok_grab: bool = hurt::is_grab(&e.name) && Byml::parse(&sarc::get(&was, &e.name).unwrap().data).unwrap().root.get(hurt::GRAB_KEY).is_none();
                        assert!(ok_grab || e.name == stats::KOTAKE_PARAM, "{} grew in {}", x.path, e.name);
                        grab_added = true;
                    }
                }
                assert!(grab_added, "{} grew", x.path);
            }
        }
        let es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&at("Pack/Actor/Enemy_Stalfos.pack.zs").z).unwrap()).unwrap();
        let was: Vec<Entry> = sarc::parse(&rf.read_zs("Pack/Actor/Enemy_Stalfos.pack.zs").unwrap()).unwrap();
        let life: &str = "Life/LifeParameters/Enemy_Stalfos.game__life__LifeParameters.bgyml";
        let Some(Node::I32(a)) = max_life(&was, life) else { panic!() };
        assert_eq!(max_life(&es, life), Some(Node::I32(a * 2)));
        let same: usize = es.iter().filter(|x| sarc::get(&was, &x.name).is_some_and(|y| y.data == x.data)).count();
        assert!(same >= es.len() - 24, "only a handful of files change, {same} of {} match", es.len());
        let look: Node = Node::U32(target::hash(target::LOOK_ONLY));
        let aims = |es: &[Entry]| -> usize { es.iter().filter(|e| stats::stem(&e.name, target::DIR, target::EXT).is_some_and(target::is_foe) && Byml::parse(&e.data).unwrap().root.get(target::KIND) == Some(&look)).count() };
        assert!(aims(&was) == 0 && aims(&es) > 0, "the Stalfos pack carries the lock-on edit next to the others");
        let paths: std::collections::BTreeSet<&str> = outs.iter().map(|x| x.path.as_str()).collect();
        assert_eq!(paths.len(), outs.len(), "no file is staged twice");
        let boss: Vec<Entry> = sarc::parse(&rf.zs.decompress(&at(minions::DODONGO_PACK).z).unwrap()).unwrap();
        let calm: Vec<Entry> = sarc::parse(&rf.read_zs(minions::DODONGO_PACK).unwrap()).unwrap();
        let moved = |n: &str| -> bool { sarc::get(&boss, n).map(|e| &e.data) != sarc::get(&calm, n).map(|e| &e.data) };
        assert!(moved(minions::DODONGO_PARAM), "King Dodongo keeps his extra Baby Dodongos");
        assert!(calm.iter().any(|e| e.name.starts_with(stats::LIFE_DIR) && moved(&e.name)), "King Dodongo keeps his scaled health");
        let count = |y: &Byml| -> usize { y.root.get("Actors").and_then(|a| a.as_arr()).map_or(0, |a| a.len()) };
        let has = |y: &Byml, g: &str| -> usize { y.root.get("Actors").and_then(|a| a.as_arr()).unwrap_or(&[]).iter().filter(|a| a.get("Gyaml").and_then(|v| v.as_str()) == Some(g)).count() };
        let adds: Vec<enemy_plan::Add> = enemy_plan::extras("seed", swap_mix::Mix::Vanilla, 100, enemy_data::data().unwrap()).unwrap();
        let solo: Vec<Out> = enemy_write::write_extras(&mut rf, &none, &adds).unwrap();
        for r in minions::ROOMS.iter() {
            let now: Byml = match outs.iter().find(|x| x.path == r.free) {
                Some(x) => Byml::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap(),
                None => rf.read_byml(r.free).unwrap(),
            };
            let base: Byml = match solo.iter().find(|x| x.path == r.free) {
                Some(x) => Byml::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap(),
                None => rf.read_byml(r.free).unwrap(),
            };
            let here: usize = if r.start.is_some() { 0 } else { r.foes.len() };
            assert_eq!(count(&now), count(&base) + here, "{} carries the extra enemies and the minions", r.free);
        }
        for s in minibosses::SPOTS.iter() {
            let now: Byml = Byml::parse(&rf.zs.decompress(&at(s.file).z).unwrap()).unwrap();
            let base: Byml = match solo.iter().find(|x| x.path == s.file) {
                Some(x) => Byml::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap(),
                None => rf.read_byml(s.file).unwrap(),
            };
            let signalled: usize = minions::ROOMS.iter().filter(|r| r.fixed == s.file && r.start.is_some()).map(|r| r.foes.len()).sum();
            assert_eq!(count(&now), count(&base) + 1 + signalled, "{} carries the miniboss and the signalled minions", s.file);
            assert_eq!(has(&now, s.mini), has(&base, s.mini) + 1);
        }
        assert!(sarc::get(&es, backup::HELPERS[backup::helper_of("Enemy_Stalfos")].1).is_some());
        let shared: Vec<Entry> = sarc::parse(&rf.zs.decompress(&at(regen::GLOBAL).z).unwrap()).unwrap();
        let vanilla: Vec<Entry> = sarc::parse(&rf.read_zs(regen::GLOBAL).unwrap()).unwrap();
        for g in hook::GRAPHS {
            assert_eq!(sarc::get(&shared, g).map(|e| &e.data), sarc::get(&vanilla, g).map(|e| &e.data), "{g} stays vanilla");
        }
        let vanilla_emits = |n: &str| -> usize { crate::ainb::Ainb::parse(&sarc::get(&vanilla, n).unwrap().data).unwrap().find_els(fx::EMIT).len() };
        for name in ["AI/Enemy_Stalfos.utility.root.ainb", "AI/EnemyBase.utility.root.ainb"] {
            let caller: crate::ainb::Ainb = crate::ainb::Ainb::parse(&sarc::get(&shared, name).unwrap().data).unwrap();
            assert_eq!((caller.find_els(regen::HEAL).len(), caller.find_els(fairy::CLEAR).len(), caller.find_els(backup::REQUEST).len(), caller.find_els(fx::EMIT).len() - vanilla_emits(name)), (4, 1, 1, 4), "{name} carries regen, fairy and backup, each with its flash");
            assert!(crate::ainb::audit(&caller).is_empty());
        }
        assert_eq!(outs.iter().filter(|x| x.path == "Pack/Actor/Enemy_Stalfos.pack.zs").count(), 1);
        let table: Byml = Byml::parse(&rf.zs.decompress(&at(regen::ACTOR_INFO).z).unwrap()).unwrap();
        let before: Byml = rf.read_byml(regen::ACTOR_INFO).unwrap();
        let heap = |y: &Byml, n: &str| -> Option<Node> { crate::pickup_pack::rows::find(y, n)?.get(crate::pickup_pack::rows::HEAP).cloned() };
        let Some(Node::I32(h)) = heap(&before, "Enemy_Stalfos") else { panic!() };
        assert_eq!(heap(&table, "Enemy_Stalfos"), Some(Node::I32(h + regen::HEAP_EXTRA + fairy::HEAP_EXTRA + backup::HEAP_EXTRA)), "the heap growth of each graph edit adds up");
        let Some(Node::I32(ph)) = heap(&before, "Player_Child") else { panic!() };
        assert_eq!(heap(&table, "Player_Child"), Some(Node::I32(ph + fairy_cutscene::PLAYER_HEAP)));
        for (file, name, used, other) in [(flows::OVER_FILE, flows::OVER_FLOW, flows::REVIVE, flows::HEART_MARK), (flows::OUT_FAIRY_FILE, flows::OUT_FAIRY_FLOW, flows::OUT_FAIRY, flows::BOTTLE_MARK)] {
            let b: crate::bfevfl::Bf = crate::bfevfl::Bf::parse(&rf.zs.decompress(&at(file).z).unwrap()).unwrap();
            let f: &crate::bfevfl::Flow = b.flows.iter().find(|f| f.name == name).unwrap();
            let told: Vec<usize> = (0..f.events.len()).filter(|&i| f.events[i].name.starts_with(flows::FAIRY_MARK)).collect();
            assert_eq!(told.len(), 1, "{name}");
            for e in f.events.iter() {
                let crate::bfevfl::Kind::Action { actor, act, next, .. } = &e.kind else { continue };
                if f.actors[*actor as usize].actions[*act as usize] == used {
                    assert!(told.contains(&(*next as usize)), "{used} is followed by the flag in {name}");
                }
            }
            assert!(f.events.iter().any(|e| e.name.starts_with(other)), "{name} keeps its other edit");
        }
        let only: Vec<Out> = stage(&mut rf, &Opts { fairy_helps: true, ..Opts::default() }, &none, "seed").unwrap();
        let mut hit: Vec<&str> = only.iter().filter(|x| x.path.starts_with("Event/")).map(|x| x.path.as_str()).collect();
        hit.sort();
        assert_eq!(hit, vec![flows::OVER_FILE, flows::OUT_FAIRY_FILE]);
        assert!(stage(&mut rf, &Opts::default(), &none, "seed").unwrap().is_empty());
    }

    #[test]
    fn the_game_files_stage_the_six_bottle_flows_and_the_notice_only_when_the_setting_is_on() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let on: Opts = Opts { no_bottles: true, ..Opts::default() };
        let outs: Vec<Out> = stage(&mut rf, &on, &none, "seed").unwrap();
        let has = |p: &str| -> bool { outs.iter().any(|x| x.path == p) };
        for (f, _) in flows::BOTTLE_FLOWS {
            assert!(has(f), "{f}");
        }
        for f in ["Event/EventFlow/Dm_SY_InsertBottle.bfevfl.zs", flows::OVER_FILE] {
            assert!(!has(f), "{f} stays as the game has it");
        }
        let langs: Vec<String> = crate::hints::languages(&rf).unwrap();
        assert_eq!(langs.len(), 16);
        for l in &langs {
            assert!(has(l), "{l}");
        }
        let flows_n: usize = outs.iter().filter(|x| x.path.starts_with("Event/EventFlow/")).count();
        assert_eq!(flows_n, flows::BOTTLE_FLOWS.len());
        let off: Vec<Out> = stage(&mut rf, &Opts::default(), &none, "seed").unwrap();
        assert!(off.is_empty(), "setting off stages nothing");
    }

    #[test]
    fn the_game_files_give_quiet_enemies_the_battle_music() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let quiet: [&str; 5] = ["Enemy_Leever", "Enemy_Leever_Big", "Enemy_Leever_Fixed", "Enemy_Moblin", "Enemy_Moblin_Club"];
        let bgm_of = |es: &[Entry], n: &str| -> Option<String> { Byml::parse(&sarc::get(es, n).unwrap().data).unwrap().root.get(battle_bgm::BGM).and_then(|v| v.as_str()).map(|s| s.to_string()) };
        let on: Opts = Opts { no_bottles: true, ..Opts::default() };
        assert!(on.packs());
        let outs: Vec<Out> = stage(&mut rf, &on, &none, "seed").unwrap();
        let mut names: Vec<String> = outs.iter().filter(|x| x.path.starts_with(ACTOR_PACKS)).map(|x| x.path.clone()).collect();
        names.sort();
        let mut want: Vec<String> = quiet.iter().map(|q| format!("Pack/Actor/{q}.pack.zs")).collect();
        want.sort();
        assert_eq!(names, want, "only the packs whose enemy has no battle music change");
        let mut t: crate::rsizetable::Rst = crate::rsizetable::load(&mut rf).unwrap();
        for x in outs.iter().filter(|x| x.path.starts_with(ACTOR_PACKS)) {
            let was: Vec<Entry> = sarc::parse(&rf.read_zs(&x.path).unwrap()).unwrap();
            let now: Vec<Entry> = sarc::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap();
            let link: String = battle_bgm::linked(&was).unwrap()[0].clone();
            assert!(link.ends_with("EnemyNoBattleBgm.game__component__BattlePresentationParam.bgyml"));
            assert_eq!(bgm_of(&was, &link), None);
            assert_eq!(sarc::get(&now, &link).map(|e| &e.data), sarc::get(&was, &link).map(|e| &e.data), "{}: the shared quiet file stays vanilla", x.path);
            let mine: String = battle_bgm::own(&link);
            assert_eq!(battle_bgm::linked(&now).unwrap(), vec![mine.clone()], "{}", x.path);
            assert_eq!(bgm_of(&now, &mine).as_deref(), Some(battle_bgm::THEME), "{}", x.path);
            let mut changed: Vec<&str> = now.iter().filter(|e| sarc::get(&was, &e.name).is_none_or(|w| w.data != e.data)).map(|e| e.name.as_str()).collect();
            changed.retain(|n| *n != mine);
            assert!(changed.len() == 1 && changed[0].starts_with(battle_bgm::ACTOR_DIR), "{} changes its actor and adds its own file: {changed:?}", x.path);
            assert!(x.new > x.old);
            assert!(crate::staging::grow_out(&mut rf, &mut t, x).unwrap() >= 1, "the pack grows in the size table");
        }
        assert!(t.get(&battle_bgm::own(battle_bgm::linked(&sarc::parse(&rf.read_zs(battle_bgm::SIZE_FROM).unwrap()).unwrap()).unwrap()[0].as_str())).is_none());
        battle_bgm::size(&mut rf, &mut t).unwrap();
        let quiet_file: String = battle_bgm::linked(&sarc::parse(&rf.read_zs(battle_bgm::SIZE_FROM).unwrap()).unwrap()).unwrap()[0].clone();
        assert!(t.get(&battle_bgm::own(&quiet_file)) >= t.get(&quiet_file), "the own file gets a size entry at least the shared one's");
        assert!(names.contains(&battle_bgm::SIZE_FROM.to_string()));
        let copies: Vec<Vec<u8>> = quiet.iter().map(|q| {
            let es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&outs.iter().find(|x| x.path.contains(&format!("/{q}."))).unwrap().z).unwrap()).unwrap();
            let link: String = battle_bgm::linked(&es).unwrap()[0].clone();
            sarc::get(&es, &link).unwrap().data.clone()
        }).collect();
        assert!(copies.windows(2).all(|w| w[0] == w[1]), "every copy gets the identical edit");
        for keep in ["Enemy_Stalfos", "Enemy_Keese", "Enemy_Dodongo", "Enemy_DungeonBoss_Ganon", "Enemy_DungeonBoss_Dodongo", "Enemy_MiddleBoss_Lizalfos", "Enemy_IronKnuckle_Black", "Enemy_Stalfos_Weak"] {
            let p: String = format!("Pack/Actor/{keep}.pack.zs");
            assert!(!names.contains(&p), "{p} already has its own music");
            let es: Vec<Entry> = sarc::parse(&rf.read_zs(&p).unwrap()).unwrap();
            let link: String = battle_bgm::linked(&es).unwrap()[0].clone();
            assert!(!battle_bgm::silent(&es, &link, 0).unwrap(), "{p}");
        }
        let boss: Vec<Entry> = sarc::parse(&rf.read_zs("Pack/Actor/Enemy_DungeonBoss_Ganon.pack.zs").unwrap()).unwrap();
        let link: String = battle_bgm::linked(&boss).unwrap()[0].clone();
        assert_eq!(bgm_of(&boss, &link).as_deref(), Some("BGM_DungeonBoss_Ganon"));
        let off: Vec<Out> = stage(&mut rf, &Opts { no_target: true, speed: 150, ..Opts::default() }, &none, "seed").unwrap();
        for q in quiet {
            let p: String = format!("Pack/Actor/{q}.pack.zs");
            let es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&off.iter().find(|x| x.path == p).unwrap().z).unwrap()).unwrap();
            let link: String = battle_bgm::linked(&es).unwrap()[0].clone();
            assert_eq!(bgm_of(&es, &link), None, "{p} stays quiet with the setting off");
        }
        assert!(stage(&mut rf, &Opts::default(), &none, "seed").unwrap().is_empty());
    }

    #[test]
    fn the_game_files_lose_enemy_lock_on_and_nothing_else() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let o: Opts = Opts { no_target: true, ..Opts::default() };
        let outs: Vec<Out> = stage(&mut rf, &o, &none, "seed").unwrap();
        let lock: u32 = target::hash(target::LOCK_ON);
        let look: u32 = target::hash(target::LOOK_ONLY);
        let idle: u32 = target::hash(target::NO_ACTION);
        let mut copies: std::collections::BTreeMap<String, Vec<u8>> = std::collections::BTreeMap::new();
        let mut packs: usize = 0;
        let mut kept: usize = 0;
        for f in pack_files(&rf, &o).unwrap() {
            let was: Vec<Entry> = sarc::parse(&rf.read_zs(&f).unwrap()).unwrap();
            let now: Vec<Entry> = match outs.iter().find(|x| x.path == f) {
                Some(x) => {
                    assert_eq!(x.new, x.old, "{f} changed size");
                    packs += 1;
                    sarc::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap()
                }
                None => was.clone(),
            };
            assert_eq!(now.len(), was.len());
            for (a, b) in now.iter().zip(was.iter()) {
                assert_eq!(a.name, b.name);
                let Some(s) = stats::stem(&a.name, target::DIR, target::EXT) else {
                    assert!(a.data == b.data, "{f} {} changed", a.name);
                    continue;
                };
                if a.data != b.data {
                    assert!(target::is_foe(s), "{f} {s} is not an enemy client");
                    assert_eq!(a.data.len(), b.data.len());
                    let seen: &Vec<u8> = copies.entry(s.to_string()).or_insert_with(|| a.data.clone());
                    assert!(*seen == a.data, "{s} differs between packs");
                } else {
                    assert!(!copies.contains_key(s), "{f} keeps an unedited copy of {s}");
                }
                assert_eq!(action(&now, s), action(&was, s), "{f} {s}");
                if kind(&was, s) != Some(lock) {
                    assert_eq!(kind(&now, s), kind(&was, s), "{f} {s}");
                    continue;
                }
                if origin(&was, s).is_some_and(|x| target::is_foe(&x)) && action(&was, s) == Some(idle) {
                    assert_eq!(kind(&now, s), Some(look), "{f} {s} can still be locked on to");
                } else {
                    assert_eq!(kind(&now, s), Some(lock), "{f} {s} lost its lock-on");
                    kept += 1;
                }
            }
        }
        assert_eq!(packs, outs.len());
        assert!(packs > 100, "{packs} packs changed");
        assert!(copies.contains_key("EnemyCommon_LockOn") && copies.contains_key("Ganon_LockOn"));
        assert!(copies.len() < 30, "{} files changed", copies.len());
        assert!(kept > 100, "{kept} lock-on clients of people, signs and objects are kept");
        assert!(!outs.iter().any(|x| x.path.contains("Player") || x.path.contains("Npc_")), "player and people packs are left alone");
    }

    #[test]
    fn the_game_files_take_a_miniboss_in_each_covered_boss_room() {
        use crate::ainb::Ainb;
        use crate::placement::hash_of;
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let o: Opts = Opts { minibosses: true, ..Opts::default() };
        assert!(o.any() && !o.packs());
        let outs: Vec<Out> = stage(&mut rf, &o, &none, "seed").unwrap();
        assert_eq!(outs.len(), 2 * minibosses::SPOTS.len());
        for (s, pair) in minibosses::SPOTS.iter().zip(outs.chunks(2)) {
            assert!(rf.has(&crate::pickup_pack::pack_of(s.mini)).unwrap(), "{} has no actor pack", s.mini);
            assert_eq!(pair[0].path, s.file);
            let was: Byml = Byml::parse(&rf.read_zs(s.file).unwrap()).unwrap();
            let now: Byml = Byml::parse(&rf.zs.decompress(&pair[0].z).unwrap()).unwrap();
            let list = |y: &Byml| -> Vec<Node> { y.root.get("Actors").and_then(|a| a.as_arr()).unwrap().to_vec() };
            let (a, b): (Vec<Node>, Vec<Node>) = (list(&was), list(&now));
            assert_eq!(b.len(), a.len() + 1);
            assert_eq!(&b[..a.len()], &a[..], "{}: the actors of the game are untouched", s.file);
            let new: &Node = &b[a.len()];
            let boss: &Node = a.iter().find(|x| x.get("Gyaml").and_then(|g| g.as_str()) == Some(s.actor)).unwrap();
            assert_eq!(new.get("Gyaml").and_then(|g| g.as_str()), Some(s.mini));
            assert_eq!(new.get("Dynamic").and_then(|d| d.get(minibosses::ROOM)), boss.get("Dynamic").and_then(|d| d.get(minibosses::ROOM)));
            let h: u64 = hash_of(new).unwrap();
            assert!(!a.iter().any(|x| hash_of(x) == Some(h)));
            let heart: &Node = a.iter().find(|x| x.get("Gyaml").and_then(|g| g.as_str()) == Some("Obj_Heart_Container") && x.get("Dynamic").and_then(|d| d.get(minibosses::ROOM)) == boss.get("Dynamic").and_then(|d| d.get(minibosses::ROOM))).unwrap();
            let pos = |n: &Node| -> Vec<f32> { n.get("Translate").and_then(|t| t.as_arr()).unwrap().iter().map(|v| if let Node::F32(f) = v { *f } else { panic!() }).collect() };
            let (m, c): (Vec<f32>, Vec<f32>) = (pos(new), pos(heart));
            let flat: f32 = ((m[0] - c[0]).powi(2) + (m[2] - c[2]).powi(2)).sqrt();
            assert!(flat > 2.0 && flat < 25.0 && (m[1] - c[1]).abs() < 1.0, "{}: {flat} from the heart container, {} above it", s.boss, m[1] - c[1]);
            let raw: Vec<u8> = rf.read(&pair[1].path).unwrap();
            assert!(pair[1].path.starts_with("Logic/") && pair[1].new > pair[1].old && pair[1].old == raw.len());
            let old: Ainb = Ainb::parse(&raw).unwrap();
            let g: Ainb = Ainb::parse(&pair[1].z).unwrap();
            assert_eq!(g.write().unwrap(), pair[1].z);
            assert!(crate::ainb::audit(&g).is_empty());
            let n: usize = old.els.len();
            let st: &minibosses::Start = s.start.as_ref().unwrap();
            let fresh: usize = if minibosses::reader(&old, st).is_some() { 0 } else { 1 };
            assert_eq!(g.els.len(), n + 1 + fresh, "{}: one node for the miniboss and at most one reader of the introduction", s.boss);
            let plain = |e: &[u8; crate::ainb::EL]| -> Vec<u8> { e.iter().enumerate().map(|(j, v)| if (0x14..0x18).contains(&j) { 0 } else { *v }).collect() };
            assert!(g.els[..n].iter().zip(old.els.iter()).all(|(x, y)| plain(x) == plain(y)), "{}: the nodes of the game are untouched", pair[1].path);
            assert_eq!(&g.params[..n], &old.params[..], "{}: the inputs of the game are untouched", pair[1].path);
            let k: usize = (n..g.els.len()).find(|&i| g.el_name(i) == minibosses::NODE).unwrap();
            let id: &str = g.prop_str(k, minibosses::NAME).unwrap();
            let groups: Vec<Node> = now.root.get("AiGroups").and_then(|x| x.as_arr()).unwrap().to_vec();
            let named = |r: &Node| r.get("Id").and_then(|v| v.as_str()) == Some(id) && r.get("Reference") == Some(&Node::U64(h));
            let home: Vec<&Node> = groups.iter().filter(|x| x.get("References").and_then(|r| r.as_arr()).is_some_and(|r| r.iter().any(named))).collect();
            assert_eq!(home.len(), 1);
            assert_eq!(minibosses::logic_file(home[0].get("Logic").and_then(|v| v.as_str()).unwrap()).unwrap(), pair[1].path);
            let hn: usize = (0..n).find(|&i| g.prop_str(i, minibosses::NAME).is_some_and(|x| x.starts_with(minibosses::HEART))).unwrap();
            let made: crate::ainb::Input = g.input(1, g.find_in(hn, 1, minibosses::CREATE).unwrap()).unwrap();
            let gone: crate::ainb::Input = g.input(1, g.find_in(k, 1, minibosses::DELETE).unwrap()).unwrap();
            assert!(made.src >= 0 && (gone.src, gone.plug) == (made.src, made.plug), "{}: the miniboss leaves on the flag that brings the heart container", s.boss);
            let born: crate::ainb::Input = g.input(1, g.find_in(k, 1, minibosses::CREATE).unwrap()).unwrap();
            let r: usize = minibosses::reader(&g, st).unwrap();
            assert_eq!((born.src, born.plug), (r as i16, 0), "{}: the miniboss is created when the introduction has played", s.boss);
            assert_eq!(born.flags & minibosses::UNSET, 0);
            assert_eq!(g.in_str(r, minibosses::FLAG_NAME), Some(st.flag().as_str()));
            assert!(plays(&mut rf, st), "{}: {} plays {}", s.boss, st.flow, st.intro);
            let twin: Vec<u8> = {
                let mut t: Ainb = old.clone();
                minibosses::wire_soul(&mut t, Some(g.prop_str(hn, minibosses::NAME).unwrap()), id, s.start.as_ref(), None).unwrap();
                t.write().unwrap()
            };
            assert_eq!(twin, pair[1].z);
        }
        let again: Vec<Out> = stage(&mut rf, &o, &none, "seed").unwrap();
        assert!(outs.iter().zip(again.iter()).all(|(x, y)| x.path == y.path && x.z == y.z), "the edit is the same on every build");
    }

    #[test]
    fn feat_with_enemy_souls_each_boss_fight_miniboss_waits_for_its_soul() {
        use crate::ainb::Ainb;
        use crate::enemy_souls::Mode as SM;
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let o: Opts = Opts { minibosses: true, ..Opts::default() };
        let plain: Vec<Out> = stage(&mut rf, &o, &none, "seed").unwrap();
        let off: Vec<Out> = stage_planned_mode(&mut rf, &o, &none, "seed", &[], &mut Vec::new(), &mut false, SM::Off).unwrap();
        assert!(plain.len() == off.len() && plain.iter().zip(off.iter()).all(|(x, y)| x.path == y.path && x.z == y.z), "souls off writes what it always wrote");
        let kinds: [&str; 4] = ["Stalfos", "Stalfos", "Stalfos", "Dinolfos"];
        let regions: [&str; 4] = ["DekuTree", "Jabu", "Forest", "Spirit"];
        for mode in [SM::Enemies, SM::Regional] {
            let outs: Vec<Out> = stage_planned_mode(&mut rf, &o, &none, "seed", &[], &mut Vec::new(), &mut false, mode).unwrap();
            for (j, s) in minibosses::SPOTS.iter().enumerate() {
                let path: &str = &plain[2 * j + 1].path;
                let g: Ainb = Ainb::parse(&outs.iter().find(|x| x.path == path).unwrap().z).unwrap();
                assert!(crate::ainb::audit(&g).is_empty());
                let old: Ainb = Ainb::parse(&rf.read(path).unwrap()).unwrap();
                let n: usize = old.els.len();
                assert_eq!(&g.params[..n], &old.params[..], "{mode:?} {}: the inputs of the game, the heart container's too, are untouched", s.boss);
                let k: usize = (n..g.els.len()).find(|&i| g.el_name(i) == minibosses::NODE && g.prop_str(i, minibosses::NAME).is_some_and(|x| x.starts_with(s.mini))).unwrap();
                let born: crate::ainb::Input = g.input(1, g.find_in(k, 1, minibosses::CREATE).unwrap()).unwrap();
                assert!(born.src >= 0 && born.flags & minibosses::UNSET == 0, "{mode:?} {}: the create input is linked", s.boss);
                assert_eq!((g.el_name(born.src as usize), born.plug), (crate::gerudo_card::AND, 1), "{mode:?} {}: the miniboss waits for an AND", s.boss);
                let srcs: Vec<(u16, u16)> = crate::gerudo_card::multi_of(&g, born.src as usize);
                let flags: Vec<Option<&str>> = srcs.iter().map(|(e, _)| g.in_str(*e as usize, minibosses::FLAG_NAME)).collect();
                let want: String = if mode == SM::Enemies { format!("Ootrr_EnemySoul_{}", kinds[j]) } else { format!("Ootrr_EnemySoul_Region_{}", regions[j]) };
                let intro: String = s.start.unwrap().flag();
                assert_eq!(flags, vec![Some(intro.as_str()), Some(want.as_str())], "{mode:?} {}", s.boss);
                assert!(srcs.iter().all(|(_, p)| *p == 0));
                println!("SOUL {mode:?} {}: {} is created on {intro} AND {want}", s.boss, g.prop_str(k, minibosses::NAME).unwrap());
            }
        }
    }

    #[test]
    fn feat_with_enemy_souls_by_enemy_no_enemy_calls_for_backup_and_by_region_calls_as_before() {
        use crate::ainb::Ainb;
        use crate::enemy_souls::Mode as SM;
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let o: Opts = Opts { backup: true, ..Opts::default() };
        let plain: Vec<Out> = stage(&mut rf, &o, &none, "seed").unwrap();
        let off: Vec<Out> = stage_planned_mode(&mut rf, &o, &none, "seed", &[], &mut Vec::new(), &mut false, SM::Off).unwrap();
        assert!(plain.len() == off.len() && plain.iter().zip(off.iter()).all(|(x, y)| x.path == y.path && x.z == y.z), "souls off writes what it always wrote");
        let calls = |rf: &mut Romfs, outs: &[Out]| -> usize {
            outs.iter()
                .filter(|x| x.path.ends_with(".pack.zs"))
                .filter(|x| sarc::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap().iter().any(|e| backup::HELPERS.iter().any(|h| h.1 == e.name) || (hook::is_caller(e) && !Ainb::parse(&e.data).unwrap().find_els(backup::REQUEST).is_empty())))
                .count()
        };
        let base: usize = calls(&mut rf, &plain);
        assert!(base >= 50, "{base} packs call for backup with souls off");
        let region: Vec<Out> = stage_planned_mode(&mut rf, &o, &none, "seed", &[], &mut Vec::new(), &mut false, SM::Regional).unwrap();
        for x in plain.iter().filter(|x| x.path.ends_with(".pack.zs")) {
            if x.path == minions::DODONGO_PACK {
                let y: &Out = region.iter().find(|y| y.path == x.path).unwrap();
                let (a, b): (Vec<Entry>, Vec<Entry>) = (sarc::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap(), sarc::parse(&rf.zs.decompress(&y.z).unwrap()).unwrap());
                assert!(a.len() == b.len() && a.iter().zip(&b).all(|(p, q)| p.name == q.name && (p.data == q.data || p.name == minions::DODONGO_PARAM)), "by region, King Dodongo calls as before");
                continue;
            }
            if x.path == minions::EGG_PACK {
                let y: &Out = region.iter().find(|y| y.path == x.path).unwrap();
                let (a, b): (Vec<Entry>, Vec<Entry>) = (sarc::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap(), sarc::parse(&rf.zs.decompress(&y.z).unwrap()).unwrap());
                assert!(a.iter().all(|p| p.name == minions::EGG_ACTOR || sarc::get(&b, &p.name).is_some_and(|q| q.data == p.data)), "by region, Queen Gohma's eggs call as before");
                assert!(b.iter().all(|q| q.name == minions::EGG_ACTOR || q.name == minions::EGG_AI_INFO || q.name == minions::EGG_AI || sarc::get(&a, &q.name).is_some()));
                assert!(sarc::get(&b, minions::EGG_AI).is_some(), "by region, the boss egg gets its private AI");
                continue;
            }
            assert!(region.iter().any(|y| y.path == x.path && y.z == x.z), "by region, {} calls as before", x.path);
        }
        let enemies: Vec<Out> = stage_planned_mode(&mut rf, &o, &none, "seed", &[], &mut Vec::new(), &mut false, SM::Enemies).unwrap();
        let (r, e): (usize, usize) = (calls(&mut rf, &region), calls(&mut rf, &enemies));
        println!("BACKUP packs that call: souls off {base}, by region {r}, by enemy {e}");
        assert_eq!((r, e), (base, 0), "by enemy, no caller can check its helper's soul, so none calls");
        assert!(!enemies.iter().any(|x| x.path == backup::GLOBAL), "by enemy, the shared AI pack is not touched");
    }

    #[test]
    fn feat_with_enemy_souls_each_boss_minion_waits_for_its_soul_and_king_dodongo_calls_no_babies() {
        use crate::ainb::Ainb;
        use crate::enemy_souls::Mode as SM;
        use crate::placement::hash_of;
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let refs = |y: &Byml, h: u64| -> bool { y.root.get("AiGroups").and_then(|g| g.as_arr()).unwrap_or(&[]).iter().any(|x| x.get("References").and_then(|r| r.as_arr()).is_some_and(|rs| rs.iter().any(|q| q.get("Reference") == Some(&Node::U64(h))))) };
        let regions: [&str; 7] = ["DekuTree", "Jabu", "Forest", "Fire", "Water", "Shadow", "Spirit"];
        let babies = |rf: &mut Romfs, outs: &[Out]| -> Vec<Option<Node>> {
            let x: &Out = outs.iter().find(|x| x.path == minions::DODONGO_PACK).expect("King Dodongo's pack is written");
            let now: Vec<Entry> = sarc::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap();
            let y: Byml = Byml::parse(&sarc::get(&now, minions::DODONGO_PARAM).unwrap().data).unwrap();
            y.root.get(minions::STAGES).unwrap().as_arr().unwrap().iter().flat_map(|s| minions::COUNTS.iter().map(|k| s.get(k).cloned())).collect()
        };
        for mode in [SM::Enemies, SM::Regional] {
            for o in [Opts::default(), Opts { health: 200, ..Opts::default() }] {
                let outs: Vec<Out> = stage_planned_mode(&mut rf, &o, &none, "seed", &[], &mut Vec::new(), &mut false, mode).unwrap();
                let got: Vec<Option<Node>> = babies(&mut rf, &outs);
                assert!(got.len() == 12 && got.iter().all(|n| *n == Some(Node::I32(0))), "{mode:?}, no Boss Minions: King Dodongo calls no Baby Dodongo, {got:?}");
            }
        }
        for o in [Opts::default(), Opts { health: 200, ..Opts::default() }] {
            let off: Vec<Out> = stage_planned_mode(&mut rf, &o, &none, "seed", &[], &mut Vec::new(), &mut false, SM::Off).unwrap();
            let plain: Vec<Out> = stage(&mut rf, &o, &none, "seed").unwrap();
            assert!(plain.len() == off.len() && plain.iter().zip(off.iter()).all(|(x, y)| x.path == y.path && x.z == y.z), "souls off writes what it always wrote");
            if let Some(x) = off.iter().find(|x| x.path == minions::DODONGO_PACK) {
                let now: Vec<Entry> = sarc::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap();
                let was: Vec<Entry> = sarc::parse(&rf.read_zs(minions::DODONGO_PACK).unwrap()).unwrap();
                assert_eq!(sarc::get(&now, minions::DODONGO_PARAM).unwrap().data, sarc::get(&was, minions::DODONGO_PARAM).unwrap().data, "souls off: King Dodongo calls his vanilla Baby Dodongos");
            }
        }
        for o in [Opts { minions: true, ..Opts::default() }, Opts { health: 200, minions: true, ..Opts::default() }] {
            let plain: Vec<Out> = stage(&mut rf, &o, &none, "seed").unwrap();
            let off: Vec<Out> = stage_planned_mode(&mut rf, &o, &none, "seed", &[], &mut Vec::new(), &mut false, SM::Off).unwrap();
            assert!(plain.len() == off.len() && plain.iter().zip(off.iter()).all(|(x, y)| x.path == y.path && x.z == y.z), "souls off writes what it always wrote");
            assert!(off.iter().any(|x| x.path == minions::DODONGO_PACK));
            for mode in [SM::Enemies, SM::Regional] {
                let outs: Vec<Out> = stage_planned_mode(&mut rf, &o, &none, "seed", &[], &mut Vec::new(), &mut false, mode).unwrap();
                let got: Vec<Option<Node>> = babies(&mut rf, &outs);
                assert!(got.len() == 12 && got.iter().all(|n| *n == Some(Node::I32(0))), "{mode:?}, Boss Minions on: King Dodongo calls no Baby Dodongo, {got:?}");
                let mut asked: usize = 0;
                for (j, r) in minions::ROOMS.iter().enumerate() {
                    let want = |g: &str| -> String { if mode == SM::Regional { format!("Ootrr_EnemySoul_Region_{}", regions[j]) } else if g == minions::BIRI { "Ootrr_EnemySoul_Biri".to_string() } else { "Ootrr_EnemySoul_Keese".to_string() } };
                    let fixed: Byml = rf.read_byml(r.fixed).unwrap();
                    let free: Byml = rf.read_byml(r.free).unwrap();
                    let Some(st) = &r.start else {
                        let x: &Out = outs.iter().find(|x| x.path == r.free).unwrap();
                        let now: Byml = Byml::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap();
                        let n: usize = list(&free).len();
                        for (i, a) in list(&now)[n..n + r.foes.len()].iter().enumerate() {
                            assert_eq!(a.get("Gyaml").and_then(|g| g.as_str()), Some(r.foes[i]));
                            let h: u64 = hash_of(a).unwrap();
                            assert!(!refs(&fixed, h) && !refs(&now, h), "{}: no graph creates minion {i}", r.boss);
                            assert_eq!(a.get(enemy_presence::KEY), Some(&enemy_presence::presence(&want(r.foes[i]))), "{mode:?} {}: minion {i}", r.boss);
                            asked += 1;
                        }
                        continue;
                    };
                    let x: usize = outs.iter().position(|x| x.path == r.fixed).unwrap();
                    let now: Byml = Byml::parse(&rf.zs.decompress(&outs[x].z).unwrap()).unwrap();
                    let n: usize = list(&fixed).len();
                    let groups: &[Node] = now.root.get("AiGroups").and_then(|g| g.as_arr()).unwrap();
                    let g: Ainb = Ainb::parse(&outs[x + 1].z).unwrap();
                    assert!(crate::ainb::audit(&g).is_empty());
                    let old: Ainb = Ainb::parse(&rf.read(&outs[x + 1].path).unwrap()).unwrap();
                    assert_eq!(&g.params[..old.els.len()], &old.params[..], "{mode:?} {}: the inputs of the game are untouched", r.boss);
                    for (i, a) in list(&now)[n..n + r.foes.len()].iter().enumerate() {
                        assert_eq!(a.get("Gyaml").and_then(|g| g.as_str()), Some(r.foes[i]));
                        assert!(a.get(enemy_presence::KEY).is_none(), "{}: a graph-created minion takes no Presence", r.boss);
                        let h: u64 = hash_of(a).unwrap();
                        let id: &str = groups.iter().filter_map(|x| x.get("References").and_then(|r| r.as_arr())).flatten().find(|q| q.get("Reference") == Some(&Node::U64(h))).and_then(|q| q.get("Id")).and_then(|v| v.as_str()).unwrap();
                        let k: usize = (old.els.len()..g.els.len()).find(|&e| g.prop_str(e, minibosses::NAME) == Some(id)).unwrap();
                        let born: crate::ainb::Input = g.input(1, g.find_in(k, 1, minibosses::CREATE).unwrap()).unwrap();
                        assert_eq!((g.el_name(born.src as usize), born.plug, born.flags & minibosses::UNSET), (crate::gerudo_card::AND, 1, 0), "{mode:?} {}: minion {i} waits for an AND", r.boss);
                        let flags: Vec<Option<&str>> = crate::gerudo_card::multi_of(&g, born.src as usize).iter().map(|(e, _)| g.in_str(*e as usize, minibosses::FLAG_NAME)).collect();
                        let (intro, w): (String, String) = (st.flag(), want(r.foes[i]));
                        assert_eq!(flags, vec![Some(intro.as_str()), Some(w.as_str())], "{mode:?} {}: minion {i}", r.boss);
                        asked += 1;
                    }
                }
                assert_eq!(asked, minions::ROOMS.iter().map(|r| r.foes.len()).sum::<usize>());
                println!("SOUL {mode:?}: {asked} boss minions wait for their soul, health {}", o.health);
            }
        }
    }

    #[test]
    fn feat_with_enemy_souls_queen_gohmas_eggs_hatch_no_larvae_and_the_deku_tree_eggs_keep_theirs() {
        use crate::enemy_souls::Mode as SM;
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let egg: &str = minions::EGG_PACK;
        let actor: &str = minions::EGG_ACTOR;
        let own_info: &str = minions::EGG_AI_INFO;
        let own_ai: &str = minions::EGG_AI;
        let shared_info: &str = minions::EGG_SHARED_AI_INFO;
        let shared_ai: &str = minions::EGG_SHARED_AI;
        let shared_holder: &str = "Component/ActorHolderParam/Enemy_Gohma_Egg.game__component__ActorHolderParam.bgyml";
        let small: &str = "Pack/Actor/Enemy_Gohma_Egg.pack.zs";
        let was: Vec<Entry> = sarc::parse(&rf.read_zs(egg).unwrap()).unwrap();
        assert!(sarc::get(&was, own_info).is_none() && sarc::get(&was, own_ai).is_none());
        let opts: [Opts; 3] = [Opts::default(), Opts { minions: true, ..Opts::default() }, Opts { health: 200, minions: true, ..Opts::default() }];
        for mode in [SM::Enemies, SM::Regional] {
            for o in opts.iter() {
                let outs: Vec<Out> = stage_planned_mode(&mut rf, o, &none, "seed", &[], &mut Vec::new(), &mut false, mode).unwrap();
                let off: Vec<Out> = stage_planned_mode(&mut rf, o, &none, "seed", &[], &mut Vec::new(), &mut false, SM::Off).unwrap();
                let eggs = |outs: &[Out]| -> Option<Vec<u8>> { outs.iter().find(|x| x.path == small).map(|x| x.z.clone()) };
                assert_eq!(eggs(&outs), eggs(&off), "{mode:?}, health {}: the Deku Tree's eggs are as without souls", o.health);
                assert_eq!(eggs(&outs).is_some(), o.health != NORMAL);
                let x: &Out = outs.iter().find(|x| x.path == egg).unwrap_or_else(|| panic!("{mode:?}, health {}, Boss Minions {}: Queen Gohma's egg pack is not written", o.health, o.minions));
                let now: Vec<Entry> = sarc::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap();
                let info: Byml = Byml::parse(&sarc::get(&now, own_info).expect("the boss egg has its own AIInfo").data).unwrap();
                assert_eq!(info.root.get("RootAIRef").and_then(Node::as_str), Some(minions::EGG_AI_REF_NEW));
                let ai: crate::ainb::Ainb = crate::ainb::Ainb::parse(&sarc::get(&now, own_ai).expect("the boss egg has its own AI").data).unwrap();
                assert_eq!(crate::ainb::title(&ai), Some(minions::EGG_AI_TITLE));
                assert!(crate::ainb::audit(&ai).is_empty(), "{mode:?}: egg AI audit");
                for (i, p) in ai.params.iter().enumerate() {
                    let s: usize = p.pl[0][0] as usize + p.pl[1][0] as usize;
                    let e: usize = s + p.pl[2][0] as usize;
                    assert!(!p.plugs[s..e].iter().any(|pl| pl.a == 6), "{mode:?}: node {i} still calls larva wake node 6");
                }
                let a: Byml = Byml::parse(&sarc::get(&now, actor).unwrap().data).unwrap();
                let slot: Option<&str> = a.root.get("Components").and_then(|c| c.get("AIInfoRef")).and_then(Node::as_str);
                assert_eq!(slot, Some(format!("?{own_info}").as_str()), "{mode:?}: the boss egg reads its own AIInfo");
                assert!(a.root.get("Components").and_then(|c| c.get("ActorHolderRef")).is_none(), "{mode:?}: the boss egg keeps the shared holder so Queen Gohma spawns");
                assert_eq!(sarc::get(&now, shared_info).unwrap().data, sarc::get(&was, shared_info).unwrap().data, "{mode:?}: shared AIInfo untouched");
                assert_eq!(sarc::get(&now, shared_ai).unwrap().data, sarc::get(&was, shared_ai).unwrap().data, "{mode:?}: shared AI untouched");
                assert_eq!(sarc::get(&now, shared_holder).unwrap().data, sarc::get(&was, shared_holder).unwrap().data, "{mode:?}: shared holder untouched");
                let moved: Vec<&str> = now.iter().filter(|e| sarc::get(&was, &e.name).map(|w| &w.data) != Some(&e.data)).map(|e| e.name.as_str()).collect();
                let life: bool = o.health != NORMAL;
                assert!(moved.iter().all(|n| *n == actor || *n == own_info || *n == own_ai || (life && n.starts_with(stats::LIFE_DIR))), "{mode:?}: {moved:?}");
                assert_eq!(moved.iter().any(|n| n.starts_with(stats::LIFE_DIR)), life, "{mode:?}: the egg keeps its scaled health");
                println!("EGG {mode:?}, health {}, Boss Minions {}: {} -> {} bytes, changed {moved:?}", o.health, o.minions, x.old, x.new);
            }
        }
        for o in opts.iter() {
            let off: Vec<Out> = stage_planned_mode(&mut rf, o, &none, "seed", &[], &mut Vec::new(), &mut false, SM::Off).unwrap();
            let plain: Vec<Out> = stage(&mut rf, o, &none, "seed").unwrap();
            assert!(plain.len() == off.len() && plain.iter().zip(off.iter()).all(|(x, y)| x.path == y.path && x.z == y.z), "souls off writes what it always wrote");
            if let Some(x) = off.iter().find(|x| x.path == egg) {
                assert!(o.health != NORMAL, "souls off: the egg pack is written only for its health");
                let es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap();
                assert!(sarc::get(&es, own_info).is_none() && sarc::get(&es, own_ai).is_none(), "souls off: the boss egg keeps the shared AI");
            }
        }
        let mut t: crate::rsizetable::Rst = crate::rsizetable::load(&mut rf).unwrap();
        assert!(t.get(own_info).is_none() && t.get(own_ai).is_none());
        minions::size(&mut rf, &mut t).unwrap();
        let n_info: u32 = t.get(own_info).expect("the boss egg's own AIInfo has a size entry");
        let n_ai: u32 = t.get(own_ai).expect("the boss egg's own AI has a size entry");
        assert!(n_info as usize >= sarc::get(&was, shared_info).unwrap().data.len());
        assert!(n_ai as usize >= sarc::get(&was, shared_ai).unwrap().data.len());
    }

    fn list(y: &Byml) -> &[Node] {
        y.root.get("Actors").and_then(|a| a.as_arr()).unwrap_or(&[])
    }

    fn plays(rf: &mut Romfs, st: &minibosses::Start) -> bool {
        let b: crate::bfevfl::Bf = crate::bfevfl::Bf::parse(&rf.read_zs(&format!("Event/EventFlow/{}.bfevfl.zs", st.flow)).unwrap()).unwrap();
        let shown: String = format!("{b:?}");
        shown.contains(&format!("{:?}", st.intro)) && shown.contains("EventTransition")
    }

    #[test]
    fn the_game_files_take_the_boss_minions() {
        use crate::placement::hash_of;
        use std::collections::BTreeSet as Set;
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let o: Opts = Opts { minions: true, ..Opts::default() };
        assert!(o.any() && !o.packs());
        let outs: Vec<Out> = stage(&mut rf, &o, &none, "seed").unwrap();
        let signalled: usize = minions::ROOMS.iter().filter(|r| r.start.is_some()).count();
        assert!(signalled >= 1);
        assert_eq!(outs.len(), minions::ROOMS.len() + signalled + 1);
        let paths: Set<&str> = outs.iter().map(|x| x.path.as_str()).collect();
        assert_eq!(paths.len(), outs.len());
        for r in minions::ROOMS.iter() {
            if let Some(st) = &r.start {
                use crate::ainb::Ainb;
                assert!(!outs.iter().any(|x| x.path == r.free), "{}: the minions are not placed in the dynamic map", r.boss);
                let x: &Out = outs.iter().find(|x| x.path == r.fixed).unwrap();
                let was: Byml = rf.read_byml(r.fixed).unwrap();
                let now: Byml = Byml::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap();
                let n: usize = list(&was).len();
                assert_eq!(list(&now).len(), n + r.foes.len());
                assert_eq!(&list(&now)[..n], list(&was));
                let room: i32 = minions::room_of(&was, r).unwrap();
                let dyn_map: Byml = rf.read_byml(r.free).unwrap();
                let ids: Set<u64> = list(&now).iter().chain(list(&dyn_map).iter()).filter_map(hash_of).collect();
                assert_eq!(ids.len(), list(&now).len() + list(&dyn_map).len(), "a hash is used twice for {}", r.boss);
                for (i, a) in list(&now)[n..].iter().enumerate() {
                    assert_eq!(a.get("Gyaml").and_then(|g| g.as_str()), Some(r.foes[i]));
                    assert_eq!(a.get("Dynamic").and_then(|d| d.get(minions::ROOM)), Some(&Node::I32(room)));
                    assert!(rf.read(&format!("Pack/Actor/{}.pack.zs", r.foes[i])).is_ok());
                }
                let groups: Vec<Node> = now.root.get("AiGroups").and_then(|g| g.as_arr()).unwrap().to_vec();
                let logic: &Out = &outs[outs.iter().position(|x| x.path == r.fixed).unwrap() + 1];
                assert!(logic.path.starts_with("Logic/"));
                let g: Ainb = Ainb::parse(&logic.z).unwrap();
                assert!(crate::ainb::audit(&g).is_empty());
                let old: Ainb = Ainb::parse(&rf.read(&logic.path).unwrap()).unwrap();
                let first: usize = old.els.len();
                let fresh: usize = if minibosses::reader(&old, st).is_some() { 0 } else { 1 };
                assert_eq!(g.els.len(), first + r.foes.len() + fresh);
                let reader: usize = minibosses::reader(&g, st).unwrap();
                assert!(plays(&mut rf, st), "{}: {} plays {}", r.boss, st.flow, st.intro);
                let hn: usize = (0..first).find(|&i| g.prop_str(i, minibosses::NAME).is_some_and(|x| x.starts_with(minibosses::HEART))).unwrap();
                let end: crate::ainb::Input = g.input(1, g.find_in(hn, 1, minibosses::CREATE).unwrap()).unwrap();
                for (i, a) in list(&now)[n..].iter().enumerate() {
                    let h: u64 = hash_of(a).unwrap();
                    let home: Vec<&Node> = groups.iter().filter(|x| x.get("References").and_then(|r| r.as_arr()).is_some_and(|rs| rs.iter().any(|q| q.get("Reference") == Some(&Node::U64(h))))).collect();
                    assert_eq!(home.len(), 1, "{}: each minion is in the group of the room graph", r.boss);
                    let id: String = home[0].get("References").and_then(|r| r.as_arr()).unwrap().iter().find(|q| q.get("Reference") == Some(&Node::U64(h))).and_then(|q| q.get("Id")).and_then(|v| v.as_str()).unwrap().to_string();
                    let at: usize = (first..g.els.len()).find(|&e| g.prop_str(e, minibosses::NAME) == Some(id.as_str())).unwrap();
                    let born: crate::ainb::Input = g.input(1, g.find_in(at, 1, minibosses::CREATE).unwrap()).unwrap();
                    assert_eq!((born.src, born.plug), (reader as i16, 0), "{}: minion {i} is created when the introduction has played and not at load", r.boss);
                    assert_eq!(born.flags & minibosses::UNSET, 0);
                    let gone: crate::ainb::Input = g.input(1, g.find_in(at, 1, minibosses::DELETE).unwrap()).unwrap();
                    assert_eq!((gone.src, gone.plug), (end.src, end.plug), "{}: minion {i} leaves when the boss is beaten", r.boss);
                }
                continue;
            }
            let x: &Out = outs.iter().find(|x| x.path == r.free).unwrap();
            let was: Byml = rf.read_byml(r.free).unwrap();
            let now: Byml = Byml::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap();
            let fixed: Byml = rf.read_byml(r.fixed).unwrap();
            let room: i32 = minions::room_of(&fixed, r).unwrap();
            let n: usize = list(&was).len();
            assert_eq!(list(&now).len(), n + r.foes.len());
            assert_eq!(&list(&now)[..n], list(&was));
            assert_eq!(x.old, was.write().unwrap().len(), "{} does not rewrite to its own size", r.free);
            let ids: Set<u64> = list(&now).iter().chain(list(&fixed).iter()).filter_map(hash_of).collect();
            assert_eq!(ids.len(), list(&now).len() + list(&fixed).len(), "a hash is used twice in {}", r.free);
            let peer = |g: &str| list(&was).iter().chain(list(&fixed).iter()).any(|a| a.get("Gyaml").and_then(|v| v.as_str()) == Some(g));
            for (i, a) in list(&now)[n..].iter().enumerate() {
                assert_eq!(a.get("Gyaml").and_then(|g| g.as_str()), Some(r.foes[i]));
                assert_eq!(a.get("Dynamic").and_then(|d| d.get(minions::ROOM)), Some(&Node::I32(room)));
                assert!(rf.read(&format!("Pack/Actor/{}.pack.zs", r.foes[i])).is_ok());
            }
            eprintln!("{}: room {room}, {:?}, already in the dungeon: {:?}", r.boss, r.foes, r.foes.iter().map(|g| peer(g)).collect::<Vec<bool>>());
        }
        let x: &Out = outs.iter().find(|x| x.path == minions::DODONGO_PACK).unwrap();
        let es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap();
        let was: Vec<Entry> = sarc::parse(&rf.read_zs(minions::DODONGO_PACK).unwrap()).unwrap();
        let rolls = |es: &[Entry]| -> Vec<i32> {
            let y: Byml = Byml::parse(&sarc::get(es, minions::DODONGO_PARAM).unwrap().data).unwrap();
            let st: &[Node] = y.root.get(minions::STAGES).unwrap().as_arr().unwrap();
            st.iter().map(|s| if let Some(Node::I32(n)) = s.get(minions::AFTER_ROLL) { *n } else { 0 }).collect()
        };
        assert_eq!(rolls(&was), vec![0, 2, 3]);
        assert_eq!(rolls(&es), vec![2, 3, 4]);
        let same: usize = es.iter().zip(was.iter()).filter(|(x, y)| x.name == y.name && x.data == y.data).count();
        assert_eq!(same, es.len() - 1);
        let both: Vec<Out> = stage(&mut rf, &Opts { boss_stats: CombatStats { health: 200, ..CombatStats::default() }, minions: true, ..Opts::default() }, &none, "seed").unwrap();
        assert_eq!(both.iter().filter(|x| x.path == minions::DODONGO_PACK).count(), 1);
        let es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&both.iter().find(|x| x.path == minions::DODONGO_PACK).unwrap().z).unwrap()).unwrap();
        assert_eq!(rolls(&es), vec![2, 3, 4]);
    }

    #[test]
    fn the_boss_room_graphs_that_get_the_adds_are_used_by_no_other_map() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let o: Opts = Opts { minibosses: true, minions: true, ..Opts::default() };
        let outs: Vec<Out> = stage(&mut rf, &o, &none, "seed").unwrap();
        let graphs: Vec<String> = outs.iter().filter(|x| x.path.starts_with("Logic/")).map(|x| x.path.trim_start_matches("Logic/").trim_end_matches('b').to_string()).collect();
        assert_eq!(graphs.len(), minions::ROOMS.iter().filter(|r| r.start.is_some()).count());
        let mut users: Vec<(String, String)> = Vec::new();
        for d in std::fs::read_dir(root.join("Banc")).unwrap() {
            let d: std::path::PathBuf = d.unwrap().path();
            for f in std::fs::read_dir(&d).unwrap() {
                let f: std::path::PathBuf = f.unwrap().path();
                let n: String = f.file_name().unwrap().to_string_lossy().to_string();
                if !n.ends_with(".bcett.byml.zs") {
                    continue;
                }
                let rel: String = format!("Banc/{}/{n}", d.file_name().unwrap().to_string_lossy());
                let raw: Vec<u8> = rf.read_zs(&rel).unwrap();
                for g in &graphs {
                    if raw.windows(g.len()).any(|w| w == g.as_bytes()) {
                        users.push((g.clone(), rel.clone()));
                    }
                }
            }
        }
        for g in &graphs {
            let maps: Vec<&str> = users.iter().filter(|(x, _)| x == g).map(|(_, m)| m.as_str()).collect();
            assert_eq!(maps.len(), 1, "{g} is used by {maps:?}");
            assert!(maps[0].ends_with("_Static.bcett.byml.zs"), "{g} is used by {maps:?}");
        }
    }

    fn out(path: &str, z: &[u8], old: usize, new: usize) -> Out {
        Out { path: path.to_string(), z: z.to_vec(), old, new }
    }

    #[test]
    fn a_file_staged_twice_is_written_once_with_the_first_size_it_had() {
        let mut late: Vec<Out> = vec![out("a", b"1", 10, 14), out("b", b"2", 5, 5)];
        merge(&mut late, vec![out("a", b"3", 14, 20), out("c", b"4", 7, 9)]);
        let got: Vec<(&str, &[u8], usize, usize)> = late.iter().map(|x| (x.path.as_str(), x.z.as_slice(), x.old, x.new)).collect();
        assert_eq!(got, vec![("a", b"3".as_slice(), 10, 20), ("b", b"2".as_slice(), 5, 5), ("c", b"4".as_slice(), 7, 9)]);
    }

    #[test]
    fn the_game_packs_carry_the_backup_call_beside_the_other_edits() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let o: Opts = Opts { health: 200, backup: true, ..Opts::default() };
        let outs: Vec<Out> = stage(&mut rf, &o, &none, "seed").unwrap();
        let pack: &str = "Pack/Actor/Enemy_Stalfos.pack.zs";
        assert_eq!(outs.iter().filter(|x| x.path == pack).count(), 1);
        for f in [backup::GLOBAL, backup::ACTOR_INFO, pack, "Pack/Actor/Enemy_Keese.pack.zs"] {
            assert!(outs.iter().any(|x| x.path == f), "{f} was not staged");
        }
        let x: &Out = outs.iter().find(|x| x.path == pack).unwrap();
        let es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap();
        let was: Vec<Entry> = sarc::parse(&rf.read_zs(pack).unwrap()).unwrap();
        let life: &str = "Life/LifeParameters/Enemy_Stalfos.game__life__LifeParameters.bgyml";
        let Some(Node::I32(a)) = max_life(&was, life) else { panic!() };
        assert_eq!(max_life(&es, life), Some(Node::I32(a * 2)));
        let global: Vec<Entry> = sarc::parse(&rf.zs.decompress(&outs.iter().find(|x| x.path == backup::GLOBAL).unwrap().z).unwrap()).unwrap();
        let graph: crate::ainb::Ainb = crate::ainb::Ainb::parse(&sarc::get(&global, "AI/Enemy_Stalfos.utility.root.ainb").unwrap().data).unwrap();
        assert_eq!(graph.find_els(backup::REQUEST).len(), 1);
        assert!(sarc::get(&es, backup::STALFOS_GRAPH).map(|e| &e.data) == sarc::get(&was, backup::STALFOS_GRAPH).map(|e| &e.data), "the module itself is vanilla");
        assert!(sarc::get(&es, backup::HELPERS[backup::helper_of("Enemy_Stalfos")].1).is_some() && sarc::get(&was, backup::HELPERS[backup::helper_of("Enemy_Stalfos")].1).is_none());
        assert_eq!(backup::holder_of(&es, "Enemy_Stalfos").unwrap().as_deref(), Some(backup::HELPERS[backup::helper_of("Enemy_Stalfos")].1));
    }

    #[test]
    fn the_horde_keeps_every_actor_id_unique_with_every_other_setting_on() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let o: Opts = Opts { no_hearts: true, no_fairies: true, no_ammo: true, lose_heart: true, no_bottles: true, no_target: true, no_dupes: true, extra: 900, respawn: true, minibosses: true, regen: true, minions: true, fairy_helps: true, backup: true, gates: true, encounters: true, cucco: true, bowling: true, spawn_combo: true, mega_like: true, ..Opts::default() };
        let outs: Vec<Out> = stage(&mut rf, &o, &none, "seed").unwrap();
        let paths: std::collections::BTreeSet<&str> = outs.iter().map(|x| x.path.as_str()).collect();
        assert_eq!(paths.len(), outs.len(), "no file is staged twice");
        assert_eq!(outs.iter().filter(|x| x.path == wake::PACK).count(), 1);
        let ids = |rf: &mut Romfs, mine: bool| -> (std::collections::HashMap<u64, usize>, usize) {
            let mut m: std::collections::HashMap<u64, usize> = std::collections::HashMap::new();
            let mut n: usize = 0;
            for f in extras::files(rf).unwrap() {
                let y: Byml = match outs.iter().find(|x| x.path == f).filter(|_| mine) {
                    Some(x) => Byml::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap(),
                    None => rf.read_byml(&f).unwrap(),
                };
                for a in y.root.get("Actors").and_then(|l| l.as_arr()).unwrap_or(&[]) {
                    if let Some(h) = crate::placement::hash_of(a) {
                        *m.entry(h).or_insert(0) += 1;
                        n += 1;
                    }
                }
            }
            (m, n)
        };
        let (was, before): (std::collections::HashMap<u64, usize>, usize) = ids(&mut rf, false);
        let (now, after): (std::collections::HashMap<u64, usize>, usize) = ids(&mut rf, true);
        assert!(after > before + 1000, "{before} then {after}");
        for (h, n) in &now {
            assert!(*n == 1 || was.get(h) == Some(n), "id {h} is used {n} times");
        }
    }

    #[test]
    fn the_zora_ambush_comes_with_more_enemies_above_1x() {
        let mut bad: Vec<String> = Vec::new();
        let off: Opts = read(&Settings::default(), &mut bad);
        assert!(!off.encounters && !off.notes().iter().any(|n| n == ambush::NOTE));
        let mut s: Settings = Settings::default();
        s.set(MORE, Value::Int(150)).unwrap();
        let o: Opts = read(&s, &mut bad);
        assert!(bad.is_empty() && o.encounters && o.notes().iter().any(|n| n == ambush::NOTE));
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let outs: Vec<Out> = stage(&mut rf, &o, &none, "seed").unwrap();
        for m in ambush::MAPS {
            assert!(outs.iter().any(|x| x.path == ambush::file(m, "Static")), "{m}");
        }
        for k in &ambush::NOOKS {
            assert!(outs.iter().any(|x| x.path == k.plan(true).graph), "the child graph of nook {}", k.name);
        }
    }

    #[test]
    fn bug_random_sizes_with_souls_off_resized_the_zora_ambush_spiders() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let (aouts, aputs): (Vec<Out>, Vec<enemy_write::Put>) = ambush::stage(&mut rf, &none).unwrap();
        let kind = |outs: &[Out], rf: &mut Romfs, file: &str, h: u64| -> Option<String> {
            let o: &Out = outs.iter().find(|x| x.path == file)?;
            let y: Byml = Byml::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            y.root.get("Actors").and_then(Node::as_arr).unwrap().iter().find(|a| crate::placement::hash_of(a) == Some(h)).and_then(|a| a.get("Gyaml").and_then(Node::as_str)).map(str::to_string)
        };
        let mut s: Settings = Settings::default();
        s.set(MORE, Value::Int(150)).unwrap();
        s.set(RANDOM_SIZES, Value::Bool(true)).unwrap();
        let mut bad: Vec<String> = Vec::new();
        let o: Opts = read(&s, &mut bad);
        assert!(bad.is_empty() && o.random_sizes && o.extra > 1);
        let mut n: usize = 0;
        let mut sized: Vec<String> = Vec::new();
        for seed in ["seed", "a", "b", "c", "d", "e", "f", "g", "h", "i"] {
            let outs: Vec<Out> = stage(&mut rf, &o, &none, seed).unwrap();
            for p in aputs.iter().filter(|p| p.id.starts_with(ambush::ROW)) {
                for h in &p.hashes {
                    let was: Option<String> = kind(&aouts, &mut rf, &p.file, *h);
                    let now: Option<String> = kind(&outs, &mut rf, &p.file, *h);
                    n += 1;
                    if was != now {
                        sized.push(format!("{seed} {} {h:016x}: {was:?} -> {now:?}", p.id));
                    }
                }
            }
        }
        println!("AMBUSH {n} spider builds over 10 seeds, {} renamed: {sized:?}", sized.len());
        assert!(n > 0);
        assert!(sized.is_empty(), "{sized:?}");
    }

    #[test]
    fn kokiri_bare_gate_stages_both_soul_barrier_and_soul_seal_in_both_modes_and_with_mix() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let kf_static: &str = "Banc/KokiriForest/KokiriForest_Child_Static.bcett.byml.zs";
        for (mode, want_flag) in [
            (crate::enemy_souls::Mode::Regional, "Ootrr_EnemySoul_Region_Kokiri"),
            (crate::enemy_souls::Mode::Enemies, "Ootrr_EnemySoul_Deku_Baba"),
        ] {
            let o: Opts = Opts { gates: true, forest_open: false, mido_gone: false, ..Opts::default() };
            let mut notes: Vec<String> = Vec::new();
            let mut gates_on: bool = false;
            let outs: Vec<Out> = stage_planned_mode(&mut rf, &o, &none, "kokiri-gate6-seal", &[], &mut notes, &mut gates_on, mode).unwrap();
            let s_out: &Out = outs.iter().find(|x| x.path == kf_static).unwrap();
            let byml: Byml = Byml::parse(&rf.zs.decompress(&s_out.z).unwrap()).unwrap();
            let actors: &[Node] = byml.root.get("Actors").and_then(Node::as_arr).unwrap();
            assert!(actors.iter().any(|a| a.get("Gyaml").and_then(Node::as_str) == Some(gates::SOUL_BARRIER)), "{mode:?}: missing {}", gates::SOUL_BARRIER);
            let seals: Vec<&Node> = actors.iter().filter(|a| a.get("Gyaml").and_then(Node::as_str) == Some("CheckAttentionActor_Soul")).collect();
            assert!(!seals.is_empty(), "{mode:?}: bare gate 6 has no CheckAttentionActor_Soul");
            assert!(
                seals.iter().any(|a| a.get("Presence").and_then(|p| p.get("FlagName")).and_then(Node::as_str) == Some(want_flag)),
                "{mode:?}: expected {want_flag} in {seals:?}"
            );
            let g06: &Out = outs.iter().find(|x| x.path.starts_with("Logic/Gimmick_EnemyGate_06_") && x.path.ends_with(".logic.module.ainb")).unwrap();
            let raw_ainb: String = String::from_utf8_lossy(&g06.z).into_owned();
            assert!(raw_ainb.contains(want_flag), "{mode:?}: {} lacks {want_flag}", g06.path);
        }
        let mixed: Opts = Opts { gates: true, forest_open: false, mido_gone: false, mix: swap_mix::Mix::PureRandom, ..Opts::default() };
        let mut notes: Vec<String> = Vec::new();
        let mut gates_on: bool = false;
        let outs: Vec<Out> = stage_planned_mode(&mut rf, &mixed, &none, "kokiri-gate6-mix", &[], &mut notes, &mut gates_on, crate::enemy_souls::Mode::Enemies).unwrap();
        let s_out: &Out = outs.iter().find(|x| x.path == kf_static).unwrap();
        let byml: Byml = Byml::parse(&rf.zs.decompress(&s_out.z).unwrap()).unwrap();
        let actors: &[Node] = byml.root.get("Actors").and_then(Node::as_arr).unwrap();
        let seals: Vec<&Node> = actors.iter().filter(|a| a.get("Gyaml").and_then(Node::as_str) == Some("CheckAttentionActor_Soul")).collect();
        assert!(!seals.is_empty(), "mixed bare gate 6 missing CheckAttentionActor_Soul");
        let g06: &Out = outs.iter().find(|x| x.path.starts_with("Logic/Gimmick_EnemyGate_06_") && x.path.ends_with(".logic.module.ainb")).unwrap();
        let raw_ainb: String = String::from_utf8_lossy(&g06.z).into_owned();
        let list_y: Option<Byml> = outs.iter().find(|x| x.path == crate::chest_slot::LIST).map(|x| Byml::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap());
        let exps: &[Node] = list_y.as_ref().and_then(|y| y.root.get("Data").and_then(|d| d.get("BoolExp")).and_then(Node::as_arr)).unwrap_or(&[]);
        let seal_has = |seal_flag: &str, soul_flag: &str| -> bool {
            if seal_flag.contains(soul_flag) {
                return true;
            }
            let h: u64 = u64::from(crate::flags::hash_name(seal_flag));
            let tok: Node = crate::bool_exp::tok(crate::bool_exp::OP_BOOL, Some(u64::from(crate::flags::hash_name(soul_flag))));
            exps.iter()
                .find(|r| crate::bool_exp::row_hash(r) == Some(h))
                .and_then(|r| r.get("Values").and_then(Node::as_arr))
                .is_some_and(|v| v.contains(&tok))
        };
        let mut swapped: bool = false;
        let mut checked_bound: bool = false;
        for h in [0x2aeff97ee0b5388cu64, 0xfc29187ae9e8945eu64] {
            let act: &Node = actors.iter().find(|a| crate::placement::hash_of(a) == Some(h)).unwrap();
            if act.get("Gyaml").and_then(Node::as_str) != Some("Enemy_Dekubaba_Withered") {
                swapped = true;
            }
            if let Some(raw_flag) = act.get("Presence").and_then(|p| p.get("FlagName")).and_then(Node::as_str).filter(|f| f.starts_with(crate::enemy_souls::souls::FLAG_PREFIX)) {
                checked_bound = true;
                let soul_flag: &str = raw_flag.split("_And_").next().unwrap_or(raw_flag);
                assert!(raw_ainb.contains(soul_flag), "mixed gate 06 barrier AINB {} lacks swapped guard flag {soul_flag}", g06.path);
                assert!(
                    seals.iter().any(|s| s.get("Presence").and_then(|p| p.get("FlagName")).and_then(Node::as_str).is_some_and(|f| seal_has(f, soul_flag))),
                    "mixed gate 06 seal lacks swapped guard flag {soul_flag}: {seals:?}"
                );
            }
        }
        assert!(swapped && checked_bound, "expected at least one swapped bound Gate 6 guard under PureRandom mix");
    }

    #[test]
    fn enemy_rando_clears_is_drown_when_in_water_without_breaking_controls_or_mixed_edits() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let off: Vec<Out> = stage(&mut rf, &Opts::default(), &none, "drown-off").unwrap();
        assert!(!off.iter().any(|x| x.path.starts_with("Pack/Actor/") && x.path.ends_with(".pack.zs")));
        let int_vals = |rf: &mut Romfs, z: &[u8]| -> Vec<(String, bool, usize)> {
            let es: Vec<Entry> = sarc::parse(&rf.zs.decompress(z).unwrap()).unwrap();
            let mut out: Vec<(String, bool, usize)> = Vec::new();
            for e in &es {
                if e.name.starts_with("BSA/InterruptSeqParam/") && e.name.ends_with(".game__bsa__InterruptSeqParam.bgyml") {
                    let y: Byml = Byml::parse(&e.data).unwrap();
                    if let Some(Node::Bool(b)) = y.root.get("InterruptSeqParam").and_then(|m| m.get("IsDrownWhenInWater")) {
                        out.push((e.name.clone(), *b, e.data.len()));
                    }
                }
            }
            out
        };
        let mix_on: Opts = Opts { mix: swap_mix::Mix::PureRandom, ..Opts::default() };
        let outs: Vec<Out> = stage(&mut rf, &mix_on, &none, "drown-on").unwrap();
        for kind in enemy_write::DROWN_KINDS {
            let path: String = enemy_write::pack(kind);
            let old_z: Vec<u8> = rf.read(&path).unwrap();
            let old_raw: Vec<u8> = rf.zs.decompress(&old_z).unwrap();
            let old_vals: Vec<(String, bool, usize)> = int_vals(&mut rf, &old_z);
            assert!(!old_vals.is_empty(), "{path}");
            let out: &Out = outs.iter().find(|x| x.path == path).unwrap_or_else(|| panic!("missing {path}"));
            let new_raw: Vec<u8> = rf.zs.decompress(&out.z).unwrap();
            assert_eq!(out.old, old_raw.len(), "{path}");
            assert_eq!(out.new, old_raw.len(), "{path}");
            assert_eq!(new_raw.len(), old_raw.len(), "{path}");
            let new_vals: Vec<(String, bool, usize)> = int_vals(&mut rf, &out.z);
            assert_eq!(new_vals.len(), old_vals.len(), "{path}");
            for ((name, _, old_len), (_, val, new_len)) in old_vals.iter().zip(new_vals.iter()) {
                assert!(!val, "{path} {name} still true");
                assert_eq!(new_len, old_len, "{path} {name} changed length");
            }
        }
        let controls: [&str; 5] = ["Enemy_Leever", "Enemy_Leever_Big", "Enemy_Leever_Fixed", "Enemy_Stalchild", "Enemy_Stalchild_Big"];
        for kind in controls {
            let path: String = enemy_write::pack(kind);
            let check_z: Vec<u8> = outs.iter().find(|x| x.path == path).map(|x| x.z.clone()).unwrap_or_else(|| rf.read(&path).unwrap());
            let vals: Vec<(String, bool, usize)> = int_vals(&mut rf, &check_z);
            assert!(!vals.is_empty() && vals.iter().all(|(_, b, _)| *b), "control {path}: {vals:?}");
        }
        let have_outs = |p: &str| -> Option<Vec<u8>> { outs.iter().find(|x| x.path == p).map(|x| x.z.clone()) };
        let rst: crate::rsizetable::Rst = crate::rsizetable::load(&mut rf).unwrap();
        let mut clone_outs: Vec<Out> = Vec::new();
        clone_outs.extend(crate::custom_enemies::darklink::stage(&mut rf, &have_outs, &rst).unwrap().outs);
        clone_outs.extend(crate::custom_enemies::gerudo::stage(&mut rf, &have_outs, &rst).unwrap().outs);
        clone_outs.extend(crate::custom_enemies::tektites::stage_with(&mut rf, &have_outs, &rst, &crate::custom_enemies::knuckles::copies(), crate::custom_enemies::knuckles::base_of, crate::custom_enemies::knuckles::build).unwrap().outs);
        clone_outs.extend(crate::custom_enemies::middle_boss_lizalfos::stage(&mut rf, &have_outs, &rst).unwrap().outs);
        clone_outs.extend(crate::custom_enemies::moblin_spear::stage(&mut rf, &have_outs, &rst).unwrap().outs);
        clone_outs.extend(crate::custom_enemies::poe::stage(&mut rf, &have_outs, &rst, &["Enemy_C_PoeFire", "Enemy_C_PoeGreen", "Enemy_C_PoeBlue", "Enemy_C_PoeRed", "Enemy_C_PoeBig"]).unwrap().outs);
        for c in ["Enemy_C_DarkLink", "Enemy_C_Gerudo", "Enemy_C_KnuckleBlack", "Enemy_C_KnuckleSilver", "Enemy_C_KnuckleWhite", "Enemy_C_MiddleBossLizalfos", "Enemy_C_MoblinSpear", "Enemy_C_PoeFire", "Enemy_C_PoeGreen", "Enemy_C_PoeBlue", "Enemy_C_PoeRed"] {
            let p: String = enemy_write::pack(c);
            let o: &Out = clone_outs.iter().find(|x| x.path == p).unwrap_or_else(|| panic!("missing clone {p}"));
            let vals: Vec<(String, bool, usize)> = int_vals(&mut rf, &o.z);
            assert!(!vals.is_empty() && vals.iter().all(|(_, b, _)| !*b), "clone {p}: {vals:?}");
        }
        let big_poe: &Out = clone_outs.iter().find(|x| x.path == enemy_write::pack("Enemy_C_PoeBig")).unwrap();
        let big_vals: Vec<(String, bool, usize)> = int_vals(&mut rf, &big_poe.z);
        assert!(big_vals.iter().any(|(n, b, _)| n == "BSA/InterruptSeqParam/Enemy_Poe_Hyrule.game__bsa__InterruptSeqParam.bgyml" && !*b), "Enemy_C_PoeBig: {big_vals:?}");
        let mut ctrl_clones: Vec<Out> = Vec::new();
        ctrl_clones.extend(crate::custom_enemies::stalchild::stage(&mut rf, &have_outs, &rst, &["Enemy_C_Stalchild", "Enemy_C_StalchildBig"]).unwrap().outs);
        ctrl_clones.extend(crate::custom_enemies::leevers::stage(&mut rf, &have_outs, &rst, &["Enemy_C_Leever", "Enemy_C_LeeverGiant"]).unwrap().outs);
        for c in ["Enemy_C_Stalchild", "Enemy_C_StalchildBig", "Enemy_C_Leever", "Enemy_C_LeeverGiant"] {
            let p: String = enemy_write::pack(c);
            let o: &Out = ctrl_clones.iter().find(|x| x.path == p).unwrap_or_else(|| panic!("missing control clone {p}"));
            let vals: Vec<(String, bool, usize)> = int_vals(&mut rf, &o.z);
            assert!(!vals.is_empty() && vals.iter().all(|(_, b, _)| *b), "control clone {p}: {vals:?}");
        }
        let combo: Opts = Opts { mix: swap_mix::Mix::PureRandom, health: 200, no_bottles: true, ..Opts::default() };
        let ed_data: &enemy_data::Data = enemy_data::data().unwrap();
        let keese_pl: &enemy_data::Placement = ed_data.placements.iter().find(|p| p.scope == enemy_data::Scope::Enemy && p.source == enemy_data::Source::Vanilla && p.kind == "Enemy_Keese" && p.can_be_swapped && !p.id.contains('/') && p.hash.is_some()).unwrap();
        let wake_entry: swap_plando::Entry = swap_plando::parse(&format!("{}:{:016x}={}", keese_pl.map, keese_pl.hash.unwrap(), horde::wake_kind())).unwrap();
        let combined: Vec<Out> = stage_planned(&mut rf, &combo, &none, "drown-combo", &[wake_entry], &mut Vec::new(), &mut false, false).unwrap();
        let wolf_pack: &Out = combined.iter().find(|x| x.path == "Pack/Actor/Enemy_Wolfos.pack.zs").unwrap();
        let wolf_es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&wolf_pack.z).unwrap()).unwrap();
        let wolf_van: Vec<Entry> = sarc::parse(&rf.read_zs("Pack/Actor/Enemy_Wolfos.pack.zs").unwrap()).unwrap();
        let wolf_vals: Vec<(String, bool, usize)> = int_vals(&mut rf, &wolf_pack.z);
        assert!(!wolf_vals.is_empty() && wolf_vals.iter().all(|(_, b, _)| !*b), "{wolf_vals:?}");
        let old_life: &Entry = wolf_van.iter().find(|e| e.name.starts_with(stats::LIFE_DIR) && e.name.ends_with(stats::LIFE_EXT)).unwrap();
        let new_life: &Entry = sarc::get(&wolf_es, &old_life.name).unwrap();
        let old_hp: i32 = match Byml::parse(&old_life.data).unwrap().root.get("MaxLife") { Some(Node::I32(v)) => *v, _ => panic!() };
        let new_hp: i32 = match Byml::parse(&new_life.data).unwrap().root.get("MaxLife") { Some(Node::I32(v)) => *v, _ => panic!() };
        assert_eq!(new_hp, stats::scaled_life(old_hp, 200));
        let mob_pack: &Out = combined.iter().find(|x| x.path == "Pack/Actor/Enemy_Moblin.pack.zs").unwrap();
        let mob_es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&mob_pack.z).unwrap()).unwrap();
        let mob_van: Vec<Entry> = sarc::parse(&rf.read_zs("Pack/Actor/Enemy_Moblin.pack.zs").unwrap()).unwrap();
        let mob_link: String = battle_bgm::linked(&mob_van).unwrap()[0].clone();
        assert_eq!(battle_bgm::linked(&mob_es).unwrap(), vec![battle_bgm::own(&mob_link)], "battle_bgm edit preserved alongside IsDrownWhenInWater: false");
        let mob_vals: Vec<(String, bool, usize)> = int_vals(&mut rf, &mob_pack.z);
        assert!(!mob_vals.is_empty() && mob_vals.iter().all(|(_, b, _)| !*b), "{mob_vals:?}");
        let kn_pack: &Out = combined.iter().find(|x| x.path == wake::PACK).unwrap();
        assert!(wake::done(&mut rf, &|p| (p == wake::PACK).then(|| kn_pack.z.clone())).unwrap(), "wake edit preserved");
        let kn_vals: Vec<(String, bool, usize)> = int_vals(&mut rf, &kn_pack.z);
        assert!(!kn_vals.is_empty() && kn_vals.iter().all(|(_, b, _)| !*b), "{kn_vals:?}");
    }

    #[test]
    fn minibosses_anywhere_setting_defaults_off_and_parses_into_opts() {
        assert_eq!(MINIBOSSES_ANYWHERE, "minibosses_anywhere");
        assert_eq!(MINIBOSSES_ANYWHERE_NUM, 762);
        let sch: &crate::settings::Schema = crate::settings::schema();
        let st: &crate::settings::Setting = sch.get(MINIBOSSES_ANYWHERE).unwrap();
        assert_eq!(st.num, 762);
        assert_eq!(st.default, Value::Bool(false));
        assert!(!st.tip.contains(';') && !st.tip.contains('\u{2014}'), "{}", st.tip);
        assert!(!Opts::default().minibosses_anywhere);
        let mut bad: Vec<String> = Vec::new();
        let mut s: Settings = Settings::default();
        assert!(!read(&s, &mut bad).minibosses_anywhere);
        let j_off: crate::json::Json = crate::json::Json::obj().with(MINIBOSSES_ANYWHERE, crate::json::Json::Bool(true));
        let l_off: Settings = Settings::from_json(&j_off).unwrap().settings;
        assert!(!read(&l_off, &mut bad).minibosses_anywhere);
        s.set(RANDOMIZER, Value::s("random")).unwrap();
        let o_false: Opts = read(&s, &mut bad);
        assert!(!o_false.minibosses_anywhere);
        assert_eq!(o_false.notes().len(), 2);
        s.set(MINIBOSSES_ANYWHERE, Value::Bool(true)).unwrap();
        let code: String = s.encode().unwrap();
        let back: Settings = Settings::decode(&code).unwrap().settings;
        let o_true: Opts = read(&back, &mut bad);
        assert!(o_true.minibosses_anywhere);
        assert_eq!(o_true.notes().len(), 3);
        assert!(o_true.notes()[2].contains("Minibosses"));
        assert!(bad.is_empty(), "{bad:?}");
    }

    #[test]
    fn picks_respects_minibosses_anywhere_flag() {
        let ed: &enemy_data::Data = enemy_data::data().unwrap();
        let o_off: Opts = Opts { mix: swap_mix::Mix::PureRandom, minibosses_anywhere: false, ..Opts::default() };
        let p_off: Vec<enemy_plan::Pick> = picks(&o_off, "mb-flag-seed", &[]).unwrap();
        assert!(!p_off.is_empty());
        for pk in &p_off {
            let from_mb: bool = ed.kind(&pk.from).is_some_and(enemy_data::Kind::is_miniboss);
            let to_mb: bool = ed.kind(&pk.to).is_some_and(enemy_data::Kind::is_miniboss);
            assert_eq!(from_mb, to_mb, "pick {} crossed miniboss boundary: {} -> {}", pk.id, pk.from, pk.to);
        }
        let o_on: Opts = Opts { mix: swap_mix::Mix::PureRandom, minibosses_anywhere: true, ..Opts::default() };
        let mut crossed: usize = 0;
        for i in 0..5 {
            let seed: String = format!("mb-flag-seed-{i}");
            let p_on: Vec<enemy_plan::Pick> = picks(&o_on, &seed, &[]).unwrap();
            for pk in &p_on {
                let from_mb: bool = ed.kind(&pk.from).is_some_and(enemy_data::Kind::is_miniboss);
                let to_mb: bool = ed.kind(&pk.to).is_some_and(enemy_data::Kind::is_miniboss);
                if from_mb != to_mb {
                    crossed += 1;
                }
            }
        }
        assert!(crossed > 0, "expected minibosses_anywhere=true to allow cross-swaps");
    }

    #[test]
    fn no_ammo_drops_note_describes_kept_supplies_and_logic_without_stale_text() {
        let mut bad: Vec<String> = Vec::new();
        let mut s: Settings = Settings::default();
        s.set(NO_AMMO, Value::Bool(true)).unwrap();
        let o: Opts = read(&s, &mut bad);
        assert!(bad.is_empty());
        let notes: Vec<String> = o.notes();
        assert_eq!(notes.len(), 1);
        let n: &str = notes[0].as_str();
        assert!(n.contains("Deku Baba sticks and nuts"), "{n}");
        assert!(n.contains("Bombchus"), "{n}");
        assert!(n.contains("Stick Pot, Nut Pot, Nut Crate"), "{n}");
        assert!(n.contains("Logic disables Deku Baba drops and overrides free Bombchu drops"), "{n}");
        assert!(!n.contains("Round 2"), "{n}");
        assert!(!n.contains(';') && !n.contains('\u{2014}'), "{n}");
    }

    #[test]
    fn fifty_seeds_with_no_ammo_drops_generate_and_are_beatable() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let opts: crate::slice::generate::GenOpts = crate::slice::generate::GenOpts { spoiler: true, ..crate::slice::generate::GenOpts::default() };
        for i in 0..50usize {
            let mut s: Settings = Settings::default();
            s.set(NO_AMMO, Value::Bool(true)).unwrap();
            if i % 4 == 1 || i % 4 == 3 {
                s.set(crate::shops::plan::SETTING, Value::s("deals_4")).unwrap();
            }
            if i % 4 == 2 || i % 4 == 3 {
                s.set(crate::slice::bombchus::SETTING, Value::Bool(true)).unwrap();
            }
            let seed: String = format!("no_ammo_{i}");
            let g: crate::slice::generate::Generated = crate::slice::generate::generate_data(&d, &s, &seed, &opts).unwrap_or_else(|e| panic!("{seed}: {e}"));
            assert!(!g.spheres.is_empty(), "{seed} had no playthrough spheres");
        }
    }

    #[test]
    fn bug_ganondorf_low_hp_threshold_deadlock() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let path: &str = "Pack/Actor/Enemy_DungeonBoss_Ganondorf.pack.zs";
        assert!(!pack_files(&rf, &Opts::default()).unwrap().iter().any(|p| p == path));
        let cases: [(Opts, i32, i32, f32); 4] = [
            (Opts { one_hit: true, ..Opts::default() }, 1, 0, 100.0),
            (Opts { health: stats::INSTA_KILL, ..Opts::default() }, 1, 0, 100.0),
            (Opts { health: 50, ..Opts::default() }, 35, 5, 20.0),
            (Opts { health: 200, ..Opts::default() }, 99, 12, 20.0),
        ];
        for (o, want_hp, want_unuse, want_pct) in cases {
            assert!(pack_files(&rf, &o).unwrap().iter().any(|p| p == path));
            let out: Out = pack_out(&mut rf, &none, path, &o).unwrap().unwrap();
            let es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&out.z).unwrap()).unwrap();
            let life_e: &Entry = sarc::get(&es, "Life/LifeParameters/Enemy_DungeonBoss_Ganondorf.game__life__LifeParameters.bgyml").unwrap();
            let hp: i32 = match Byml::parse(&life_e.data).unwrap().root.get("MaxLife") {
                Some(Node::I32(v)) => *v,
                _ => panic!("missing MaxLife"),
            };
            assert_eq!(hp, want_hp, "opts={o:?}");
            let boss_e: &Entry = sarc::get(&es, "Game/DungeonBossCommonParam/Enemy_DungeonBoss_Ganondorf.game__enemy__DungeonBossCommonParam.bgyml").unwrap();
            let boss_y: Byml = Byml::parse(&boss_e.data).unwrap();
            let ct: &Node = boss_y.root.get("ChanceTimeParameters").unwrap();
            for key in ["Default", "Final"] {
                let u: i32 = match ct.get(key).unwrap().get("AdditionalChanceTimeUnuseDamage") {
                    Some(Node::I32(v)) => *v,
                    _ => panic!("missing AdditionalChanceTimeUnuseDamage in {key}"),
                };
                assert_eq!(u, want_unuse, "{key} opts={o:?}");
                assert!(u < hp, "{key} unuse {u} >= hp {hp}");
            }
            let fly_e: &Entry = sarc::get(&es, "Game/BSA/ActionVerbContainerSelector/Enemy_DungeonBoss_Ganondorf_FlyingBattle_SecoundHalf.game__bsa__ActionVerbContainerSelector.bgyml").unwrap();
            let fly_y: Byml = Byml::parse(&fly_e.data).unwrap();
            let c2: &Node = &fly_y.root.get("ActionVerbContainers").unwrap().as_arr().unwrap()[2];
            let pct: f32 = match c2.get("PickConditions").unwrap().as_arr().unwrap()[0].get("LifePercent") {
                Some(Node::F32(v)) => *v,
                _ => panic!("missing LifePercent"),
            };
            assert_eq!(pct, want_pct, "opts={o:?}");
            let trigger_pct: f32 = ((want_unuse + 2).min(hp) as f32 / hp as f32) * 100.0;
            assert!(trigger_pct <= pct, "trigger {trigger_pct}% > LifePercent {pct}% for opts={o:?}");
        }
    }

    #[test]
    fn bug_kotake_koume_confusion_anime_and_sync_life() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let kotake_p: &str = "Pack/Actor/Enemy_DungeonBoss_Kotake.pack.zs";
        let koume_p: &str = "Pack/Actor/Enemy_DungeonBoss_Koume.pack.zs";
        let mgr_p: &str = "Pack/Actor/Enemy_KotakeKoumeBattleManager.pack.zs";
        let off_files: Vec<String> = pack_files(&rf, &Opts::default()).unwrap();
        for p in [kotake_p, koume_p, mgr_p] {
            assert!(!off_files.iter().any(|x| x == p));
        }
        let param_name: &str = "Game/KotakeParam/Enemy_DungeonBoss_Kotake.game__enemy__KotakeParam.bgyml";
        let mgr_name: &str = "Component/Blackboard/BlackboardParamTable/Enemy_KotakeKoumeBattleManager.engine__component__BlackboardParamTable.bgyml";
        let cases: [(Opts, i32); 4] = [
            (Opts { one_hit: true, ..Opts::default() }, 1),
            (Opts { health: stats::INSTA_KILL, ..Opts::default() }, 1),
            (Opts { health: 50, ..Opts::default() }, 6),
            (Opts { health: 200, ..Opts::default() }, 24),
        ];
        for (o, want_hp) in cases {
            let files: Vec<String> = pack_files(&rf, &o).unwrap();
            for p in [kotake_p, koume_p, mgr_p] {
                assert!(files.iter().any(|x| x == p));
            }
            for p in [kotake_p, koume_p] {
                let out: Out = pack_out(&mut rf, &none, p, &o).unwrap().unwrap();
                let es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&out.z).unwrap()).unwrap();
                let pe: &Entry = sarc::get(&es, param_name).unwrap();
                let y: Byml = Byml::parse(&pe.data).unwrap();
                let arr: &[Node] = y.root.get("ConfusionAnimeParam").unwrap().as_arr().unwrap();
                assert_eq!(arr.len(), want_hp as usize, "{p} opts={o:?}");
                for (i, item) in arr.iter().enumerate() {
                    let hp: i32 = (i + 1) as i32;
                    assert_eq!(item.get("Life"), Some(&Node::I32(hp)), "{p} hp={hp} opts={o:?}");
                    if want_hp <= 4 {
                        assert!(item.get("IsFakeAnime").is_none());
                        assert!(item.get("AttackerProvokeStartFrame").is_none());
                        assert!(item.get("FollowerProvokeEndFrame").is_none());
                    } else if hp <= want_hp / 3 {
                        assert_eq!(item.get("IsFakeAnime"), Some(&Node::Bool(true)));
                        assert_eq!(item.get("AttackerProvokeStartFrame"), Some(&Node::F32(180.0)));
                        assert_eq!(item.get("FollowerProvokeEndFrame"), Some(&Node::F32(300.0)));
                    } else if hp <= (2 * want_hp) / 3 {
                        assert!(item.get("IsFakeAnime").is_none());
                        assert_eq!(item.get("AttackerProvokeStartFrame"), Some(&Node::F32(180.0)));
                        assert!(item.get("FollowerProvokeEndFrame").is_none());
                    } else {
                        assert!(item.get("IsFakeAnime").is_none());
                        assert!(item.get("AttackerProvokeStartFrame").is_none());
                        assert!(item.get("FollowerProvokeEndFrame").is_none());
                    }
                }
                if want_hp == 24 {
                    let mut rst: crate::rsizetable::Rst = crate::rsizetable::load(&mut rf).unwrap();
                    let before: u32 = rst.get(param_name).unwrap();
                    let grown: usize = crate::staging::grow_out(&mut rf, &mut rst, &out).unwrap();
                    assert!(grown >= 1, "{p} expected RSTB growth");
                    assert!(rst.get(param_name).unwrap() > before, "{p} inner KotakeParam RSTB did not grow");
                }
            }
            let mgr_out: Out = pack_out(&mut rf, &none, mgr_p, &o).unwrap().unwrap();
            let mgr_es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&mgr_out.z).unwrap()).unwrap();
            let mgr_e: &Entry = sarc::get(&mgr_es, mgr_name).unwrap();
            let mgr_y: Byml = Byml::parse(&mgr_e.data).unwrap();
            let s32s: &[Node] = mgr_y.root.get("BlackboardParamS32Array").unwrap().as_arr().unwrap();
            let sync: &Node = s32s.iter().find(|x| x.get("BBKey").and_then(Node::as_str) == Some("SyncLife")).unwrap();
            assert_eq!(sync.get("InitVal"), Some(&Node::I32(want_hp)), "SyncLife opts={o:?}");
        }
    }
}
