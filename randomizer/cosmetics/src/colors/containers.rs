//! Manual cosmetic slots for the body and accent of each container reward class.
//! Their order is also used by the editor's share strings. Append future slots
//! without moving existing ones.

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Category {
    SmallKey,
    BossKey,
    Piece,
    Heart,
    Skull,
    Major,
    Junk,
}

impl Category {
    pub const ALL: [Self; 7] = [
        Self::SmallKey,
        Self::BossKey,
        Self::Piece,
        Self::Heart,
        Self::Skull,
        Self::Major,
        Self::Junk,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::SmallKey => "Small keys",
            Self::BossKey => "Boss keys",
            Self::Piece => "Pieces of Heart",
            Self::Heart => "Heart Containers",
            Self::Skull => "Gold Skulltula Tokens",
            Self::Major => "Major items",
            Self::Junk => "Other items",
        }
    }
}

pub const GROUPS: [(&str, &str, &str); 3] = [
    ("pot", "Pots", "Shoulder"),
    ("crate", "Crates", "Crossbeam"),
    ("chest", "Chests", "Trim"),
];

/// Stable key shared by the editor, CLI, build requests and color strings.
pub fn part_id(group: &str, category: Category, accent: bool) -> String {
    let reward = [
        "small_key",
        "boss_key",
        "piece",
        "heart",
        "skull",
        "major",
        "junk",
    ][category as usize];
    format!(
        "container_{group}_{reward}_{}",
        if accent { "accent" } else { "body" }
    )
}

pub fn is_part(id: &str) -> bool {
    GROUPS.iter().any(|(group, _, _)| {
        Category::ALL.into_iter().any(|category| {
            id == part_id(group, category, false) || id == part_id(group, category, true)
        })
    })
}

/// Colors from the original container designs. Other rewards have no default
/// tint. With pot cosmetics active, this lets junk pots use their original clay.
pub fn default_color(group: &str, category: Category, accent: bool) -> Option<[u8; 3]> {
    const IVORY: [u8; 3] = [255, 244, 211];
    const CHARCOAL: [u8; 3] = [54, 59, 68];
    const BLUE: [u8; 3] = [43, 90, 160];
    const PURPLE: [u8; 3] = [154, 85, 211];
    const GOLD: [u8; 3] = [255, 211, 147];
    const SILVER: [u8; 3] = [234, 243, 255];
    const RUBY: [u8; 3] = [217, 38, 59];
    const RED: [u8; 3] = [255, 57, 74];
    let pair = match (group, category) {
        (_, Category::Junk) => return None,
        ("crate" | "pot", Category::Skull) => [CHARCOAL, IVORY],
        ("crate", Category::SmallKey) => [IVORY, BLUE],
        ("pot", Category::SmallKey) => [SILVER, BLUE],
        ("crate", Category::BossKey) => [BLUE, IVORY],
        ("pot", Category::BossKey) => [BLUE, GOLD],
        ("crate", Category::Piece) => [IVORY, RED],
        ("pot", Category::Piece | Category::Heart) => [IVORY, RUBY],
        ("crate", Category::Heart) => [RED, IVORY],
        ("crate" | "pot", Category::Major) => [PURPLE, CHARCOAL],
        (_, Category::SmallKey) => [[251, 220, 175], SILVER],
        (_, Category::BossKey) => [BLUE, GOLD],
        (_, Category::Piece) => [RUBY, SILVER],
        (_, Category::Heart) => [RUBY, GOLD],
        (_, Category::Skull) => [CHARCOAL, GOLD],
        (_, Category::Major) => [PURPLE, CHARCOAL],
    };
    Some(pair[usize::from(accent)])
}

/// Uses the same seed and shared hue as the regular color editor.
pub fn roll(style: super::Colors, seed: &str, id: &str) -> [u8; 3] {
    use crate::rng::Rng;
    if style == super::Colors::Shared {
        let base = super::roll(&mut Rng::from_text(&format!("{seed} colors shared")));
        super::shade_of(base, &mut Rng::from_text(&format!("{seed} colors shade {id}")))
    } else {
        super::part_roll(seed, id)
    }
}
