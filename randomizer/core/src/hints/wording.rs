const BARE: [&str; 10] = [
    "Din's Fire",
    "Farore's Wind",
    "Nayru's Love",
    "Zelda's Lullaby",
    "Epona's Song",
    "Saria's Song",
    "Sun's Song",
    "Ruto's Letter",
    "Zelda's Letter",
    "Double Defense",
];

const ONE: [&str; 9] = [
    "Piece of Heart",
    "Heart Container",
    "Recovery Heart",
    "Bottle",
    "Deku Shield",
    "Hylian Shield",
    "Mirror Shield",
    "Magic Bean",
    "Magic Bean Pack",
];

const FIXED: [(&str, &str); 14] = [
    ("Rupee (1)", "a green rupee"),
    ("Rupees (5)", "a blue rupee"),
    ("Rupees (20)", "a red rupee"),
    ("Rupees (50)", "a purple rupee"),
    ("Rupees (200)", "a gold rupee"),
    ("Rupees", "a handful of rupees"),
    ("Bombs", "a bundle of bombs"),
    ("Bombchus", "a bundle of Bombchus"),
    ("Arrows", "a bundle of arrows"),
    ("Deku Seeds", "a pouch of Deku Seeds"),
    ("Deku Nuts", "a handful of Deku Nuts"),
    ("Deku Sticks", "a bundle of Deku Sticks"),
    ("Magic Jar (Large)", "a large Magic Jar"),
    ("Milk", "a bottle of Milk"),
];

fn counted(name: &str) -> Option<String> {
    let (base, n): (&str, &str) = name.strip_suffix(')')?.rsplit_once(" (")?;
    let n: u32 = n.parse().ok()?;
    let thing: &str = match base {
        "Bomb" => "bomb",
        "Bombs" => "bombs",
        "Arrows" => "arrows",
        _ => base,
    };
    let holder: &str = if base == "Deku Seeds" { "pouch" } else { "bundle" };
    Some(if n == 1 { format!("a {thing}") } else { format!("a {holder} of {n} {thing}") })
}

pub fn of(name: &str) -> String {
    let name: String = crate::npc_hints::pretty(name).replace(" (Out of Logic)", "").replace(" (Treasure Chest Game)", "");
    let name: &str = name.as_str();
    if let Some((_, t)) = FIXED.iter().find(|(n, _)| *n == name) {
        return t.to_string();
    }
    if let Some(t) = counted(name) {
        return t;
    }
    if BARE.contains(&name) {
        return name.to_string();
    }
    if ONE.contains(&name) || name.starts_with("Bottle with ") {
        return format!("a {name}");
    }
    format!("the {name}")
}

#[cfg(test)]
mod tests {
    use crate::hints::item_text;

    fn reads(rows: &[(&str, &str)]) {
        for (item, want) in rows {
            assert_eq!(item_text(item), *want, "{item}");
        }
    }

    #[test]
    fn rupees_are_named_by_their_colour_and_a_trap_reads_as_a_green_one() {
        reads(&[
            ("Rupee (1)", "a green rupee"),
            ("Ice Trap", "a green rupee"),
            ("Rupees (5)", "a blue rupee"),
            ("Rupees (20)", "a red rupee"),
            ("Rupees (50)", "a purple rupee"),
            ("Rupees (200)", "a gold rupee"),
            ("Rupees", "a handful of rupees"),
            ("Rupee (Treasure Chest Game) (1)", "a green rupee"),
            ("Rupees (Treasure Chest Game) (20)", "a red rupee"),
        ]);
    }

    #[test]
    fn ammo_reads_as_one_bundle() {
        reads(&[
            ("Bomb (1)", "a bomb"),
            ("Bombs (5)", "a bundle of 5 bombs"),
            ("Bombs (20)", "a bundle of 20 bombs"),
            ("Bombs", "a bundle of bombs"),
            ("Bombchus (10)", "a bundle of 10 Bombchus"),
            ("Bombchus", "a bundle of Bombchus"),
            ("Arrows (30)", "a bundle of 30 arrows"),
            ("Arrows", "a bundle of arrows"),
            ("Deku Seeds (30)", "a pouch of 30 Deku Seeds"),
            ("Deku Seeds", "a pouch of Deku Seeds"),
            ("Deku Nuts (10)", "a bundle of 10 Deku Nuts"),
            ("Deku Nuts", "a handful of Deku Nuts"),
            ("Deku Stick (1)", "a Deku Stick"),
            ("Deku Sticks (3)", "a bundle of 3 Deku Sticks"),
            ("Deku Sticks", "a bundle of Deku Sticks"),
            ("Made Up Thing (1)", "a Made Up Thing"),
            ("Made Up Things (4)", "a bundle of 4 Made Up Things"),
        ]);
    }

    #[test]
    fn other_items_take_the_article_and_apostrophe_they_need() {
        reads(&[
            ("Recovery Heart", "a Recovery Heart"),
            ("Magic Jar (Large)", "a large Magic Jar"),
            ("Milk", "a bottle of Milk"),
            ("Double Defense", "Double Defense"),
            ("Dins Fire", "Din's Fire"),
            ("Farores Wind", "Farore's Wind"),
            ("Nayrus Love", "Nayru's Love"),
            ("Zeldas Lullaby", "Zelda's Lullaby"),
            ("Eponas Song", "Epona's Song"),
            ("Sarias Song", "Saria's Song"),
            ("Suns Song", "Sun's Song"),
            ("Rutos Letter", "Ruto's Letter"),
            ("Zeldas Letter", "Zelda's Letter"),
            ("Biggoron Sword", "the Biggoron's Sword"),
            ("Song of Time", "the Song of Time"),
            ("Boomerang", "the Boomerang"),
            ("Piece of Heart", "a Piece of Heart"),
            ("Piece of Heart (Out of Logic)", "a Piece of Heart"),
            ("Piece of Heart (Treasure Chest Game)", "a Piece of Heart"),
            ("Heart Container", "a Heart Container"),
            ("Bottle", "a Bottle"),
            ("Bottle with Big Poe", "a Bottle with Big Poe"),
            ("Deku Shield", "a Deku Shield"),
            ("Hylian Shield", "a Hylian Shield"),
            ("Mirror Shield", "a Mirror Shield"),
            ("Magic Bean", "a Magic Bean"),
            ("Magic Bean Pack", "a Magic Bean Pack"),
        ]);
    }

    #[test]
    fn no_item_a_stone_can_name_shows_a_bracketed_count() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let kinds: [&str; 4] = ["Item", "Refill", "Song", "DungeonReward"];
        for i in d.items.iter().filter(|i| kinds.contains(&i.kind.as_str())) {
            let t: String = item_text(&i.name);
            assert!(!t.contains(['(', ')']), "{}: {t}", i.name);
            assert!(!t.contains("Progressive"), "{}: {t}", i.name);
        }
    }
}
