use std::collections::BTreeMap as BM;

const LANGS: [(&str, &str); 16] = [
    ("CNzh", "Chinese (simplified)"),
    ("EUde", "German"),
    ("EUen", "UK English"),
    ("EUes", "Spanish (Europe)"),
    ("EUfr", "French (Europe)"),
    ("EUit", "Italian"),
    ("EUnl", "Dutch"),
    ("EUpl", "Polish"),
    ("EUru", "Russian"),
    ("JPja", "Japanese"),
    ("KRko", "Korean"),
    ("TWzh", "Chinese (traditional)"),
    ("USen", "US English"),
    ("USes", "Spanish (Americas)"),
    ("USfr", "French (Canada)"),
    ("USpt", "Portuguese (Brazil)"),
];

const MAP_TAGS: [&str; 5] = ["Child", "Adult", "Alternative", "Static", "Dynamic"];

const SMALL: [&str; 5] = ["Of", "The", "And", "In", "To"];

pub fn readable(path: &str, rule: &str, kinds: &BM<String, String>) -> String {
    let file: &str = path.rsplit('/').next().unwrap_or(path);
    let parts: Vec<&str> = untagged(file);
    let stem: &str = parts.first().copied().unwrap_or("");
    let out: String = match rule {
        "banc_map" => banc_map(stem),
        "actor" => kinds.get(stem).cloned().unwrap_or_else(|| words(stem)),
        "logic_prefab" => prefab(stem),
        "language" => LANGS.iter().find(|(c, _)| *c == stem).map(|(_, n)| format!("Text: {n}")).unwrap_or_else(|| words(stem)),
        "rstbl" => stem.to_string(),
        "flow" => stem.replace('_', " "),
        "graph" => {
            let keep: usize = if parts.len() > 1 { parts.len() - 1 } else { parts.len() };
            parts[..keep].join(" ").replace('_', " ")
        }
        _ => words(stem),
    };
    let out: String = out.split_whitespace().collect::<Vec<&str>>().join(" ");
    if out.is_empty() { file.to_string() } else { out }
}

fn untagged(file: &str) -> Vec<&str> {
    let all: Vec<&str> = file.split('.').collect();
    let mut kept: Vec<&str> = Vec::new();
    let mut i: usize = 0;
    while i < all.len() {
        let p: &str = all[i];
        let num: bool = all.get(i + 1).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        if p == "Product" && num {
            i += 2;
            continue;
        }
        if !(p.is_empty() || p == "zs" || p == "Nin_Ounce_NVN2" || p == "release" || (i > 0 && p.contains("__"))) {
            kept.push(p);
        }
        i += 1;
    }
    kept
}

fn words(s: &str) -> String {
    let cs: Vec<char> = s.chars().collect();
    let mut out: String = String::new();
    for (i, &c) in cs.iter().enumerate() {
        if c == '_' {
            out.push(' ');
            continue;
        }
        let prev: Option<char> = if i > 0 { Some(cs[i - 1]) } else { None };
        let next: Option<char> = cs.get(i + 1).copied();
        let cut: bool = c.is_uppercase()
            && prev.is_some_and(|p| p.is_lowercase() || (p.is_uppercase() && next.is_some_and(char::is_lowercase)));
        if cut {
            out.push(' ');
        }
        out.push(c);
    }
    let ws: Vec<String> = out.split_whitespace().enumerate().map(|(i, w)| if i > 0 && SMALL.contains(&w) { w.to_lowercase() } else { w.to_string() }).collect();
    ws.join(" ")
}

fn banc_map(stem: &str) -> String {
    let (tags, name): (Vec<&str>, Vec<&str>) = stem.split('_').partition(|p| MAP_TAGS.contains(p));
    let base: String = words(&name.join("_"));
    if tags.is_empty() {
        return base;
    }
    let low: Vec<String> = tags.iter().map(|t| t.to_lowercase()).collect();
    format!("{base} ({})", low.join(", "))
}

fn prefab(stem: &str) -> String {
    let Some((name, hash)) = stem.rsplit_once("_Prefab_") else { return words(stem) };
    match name.split_once("_Level_Room_") {
        Some((map, room)) => format!("{}, room {room} ({hash})", words(map)),
        None => format!("{} ({hash})", words(name)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none() -> BM<String, String> {
        BM::new()
    }

    #[test]
    fn feat_files_show_readable_names_per_rule() {
        let k: BM<String, String> = BM::from([("Enemy_Tektite_Red".to_string(), "Tektite Red".to_string())]);
        let cases: [(&str, &str, &str); 17] = [
            ("Banc/Graveyard/Graveyard_Child_Static.bcett.byml.zs", "banc_map", "Graveyard (child, static)"),
            ("Banc/KakarikoVillage/KakarikoVillage_Adult_Alternative_Dynamic.bcett.byml.zs", "banc_map", "Kakariko Village (adult, alternative, dynamic)"),
            ("Banc/BottomOfTheWell/BottomOfTheWell_Static.bcett.byml.zs", "banc_map", "Bottom of the Well (static)"),
            ("Banc/TheMarket/TheMarket_Child_Static.bcett.byml.zs", "banc_map", "The Market (child, static)"),
            ("Pack/Actor/Enemy_Tektite_Red.pack.zs", "actor", "Tektite Red"),
            ("Pack/Actor/Obj_Heart_Piece.pack.zs", "actor", "Obj Heart Piece"),
            ("Logic/BottomOfTheWell_Level_Room_06_Prefab_9f8c.logic.module.ainb", "logic_prefab", "Bottom of the Well, room 06 (9f8c)"),
            ("Logic/AFKProtectionArea_Prefab_9e14.logic.module.ainb", "logic_prefab", "AFK Protection Area (9e14)"),
            ("Mals/USen.Product.110.sarc.zs", "language", "Text: US English"),
            ("Mals/JPja.Product.110.sarc.zs", "language", "Text: Japanese"),
            ("RSDB/ActorInfo.Product.111.rstbl.byml.zs", "rstbl", "ActorInfo"),
            ("Component/BSAParam/Enemy_Tektite_Red.game__component__BSAParam.bgyml", "param", "Enemy Tektite Red"),
            ("Event/EventFlow/Animal_Cow_LinkHouse.bfevfl.zs", "flow", "Animal Cow LinkHouse"),
            ("AI/Tektite.brain.LandBattle.module.ainb", "graph", "Tektite brain LandBattle module"),
            ("System/Resource/ResourceSizeTable.Product.111.Nin_Ounce_NVN2.rsizetable.zs", "default", "Resource Size Table"),
            ("Shader/Foo_Bar.release.bfsha", "default", "Foo Bar"),
            ("Pack/Actor/Obj_Heart_Piece.pack.zs", "no_such_rule", "Obj Heart Piece"),
        ];
        for (p, r, want) in cases {
            assert_eq!(readable(p, r, &k), want, "{p} as {r}");
        }
    }

    #[test]
    fn bug_files_whose_name_starts_with_a_double_underscore_part_are_named_by_their_extension() {
        let cases: [(&str, &str, &str); 4] = [
            ("Phive/Shape/Dcc/CmnTex_Map_CityPropsA_Candelabra_A_01__Physical.Nin_Ounce_NVN2.bphsh.zs", "default", "Cmn Tex Map City Props A Candelabra A 01 Physical"),
            ("Tex/CmnTex_Map__DodongoCave_Rock_A_Gn0.bntx.zs", "default", "Cmn Tex Map Dodongo Cave Rock A Gn0"),
            ("Phive/ShapeParam/DgnObj_Small_Box2x2x4Top_01__Physical.phive__ShapeParam.bgyml", "param", "Dgn Obj Small Box2x2x4Top 01 Physical"),
            ("System/CombinationDataTableData/Amos_AlwaysRespawn_game__death__DeathReasonProcedures.pp__CombinationDataTableData.bgyml", "default", "Amos Always Respawn game death Death Reason Procedures"),
        ];
        for (p, r, want) in cases {
            assert_eq!(readable(p, r, &none()), want, "{p} as {r}");
        }
    }

    #[test]
    fn feat_a_name_of_only_tags_shows_the_real_file_name() {
        for r in ["default", "param", "graph", "banc_map", "actor", "logic_prefab", "flow", "language", "rstbl"] {
            assert_eq!(readable("X/Product.111.zs", r, &none()), "Product.111.zs", "{r}");
            assert_eq!(readable(".zs", r, &none()), ".zs", "{r}");
        }
    }
}
