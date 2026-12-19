use std::ops::RangeInclusive as Ri;

use crate::error::{Error as E, Res};
use crate::json::{self, Json};

const SHIPPED: &str = include_str!("../../../../data/flair_layout.json");

const ELEMENT: &str = "flair";
const OLD_TOP: &str = "play";
const PLAY: [&str; 3] = ["normal", "pro", "master"];
const SCREENS: [&str; 6] = [PLAY[0], PLAY[1], PLAY[2], "pause", "game_over", "the_end"];
const ICONS: [&str; 3] = ["randomness_icon", "difficulty_icon", "game_overs_icon"];
const NUMBERS: [&str; 3] = ["randomness", "difficulty", "game_overs"];
const PLAY_TIME: &str = "play_time";
const KEYS: [&str; 3] = ["x", "y", "size"];

const SIZES: Ri<f64> = 16.0..=400.0;
const SCREEN_HALF: (f64, f64) = (1920.0, 1080.0);
const TOUCH: f64 = 0.00001;
const ICON_BOX: (f64, f64) = (1.0, 1.0);
const NUMBER_BOX: (f64, f64) = (1.5, 0.7);
const PLAY_TIME_BOX: (f64, f64) = (2.42, 0.7);
const FOLLOW_MOVES: &[f64] = &[32.0, -28.0, -88.0];
const NO_MOVES: &[f64] = &[0.0];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Place {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) size: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Screen {
    pub(crate) icons: [Option<Place>; 3],
    pub(crate) numbers: [Option<Place>; 3],
    pub(crate) play_time: Option<Place>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub(crate) follow: bool,
    pub(crate) play: Screen,
    pub(crate) pause: Screen,
    pub(crate) game_over: Screen,
    pub(crate) the_end: Screen,
}

fn fault(at: &str, what: &str) -> E {
    E::Msg(format!("flair layout: {at}: {what}"))
}

fn fields<'a>(at: &str, v: &'a Json) -> Res<&'a [(String, Json)]> {
    v.as_obj().ok_or_else(|| fault(at, &format!("expected an object, found {}", v.kind())))
}

fn place(at: &str, v: &Json, wh: (f64, f64), moves: &[f64]) -> Res<Place> {
    let mut got: [Option<f64>; 3] = [None; 3];
    for (key, n) in fields(at, v)? {
        let i: usize = KEYS.iter().position(|k| k == key).ok_or_else(|| fault(at, &format!("unknown key {key}")))?;
        got[i] = Some(n.as_f64().ok_or_else(|| fault(at, &format!("{key} is not a number")))?);
    }
    let [Some(x), Some(y), Some(size)] = got else {
        return Err(fault(at, "needs x, y and size"));
    };
    if !SIZES.contains(&size) {
        return Err(fault(at, &format!("size {size} is outside {}..{}", SIZES.start(), SIZES.end())));
    }
    let (w, half_h): (f64, f64) = (size * wh.0, size * wh.1 / 2.0);
    if x < -SCREEN_HALF.0 || x + w > SCREEN_HALF.0 + TOUCH || moves.iter().any(|m| (y + m).abs() + half_h > SCREEN_HALF.1 + TOUCH) {
        return Err(fault(at, "leaves the screen"));
    }
    Ok(Place { x: x as f32, y: y as f32, size: size as f32 })
}

fn screen(name: &str, v: &Json) -> Res<(bool, Screen)> {
    let play: bool = PLAY.contains(&name);
    let (mut follow, mut pieces): (Option<bool>, Option<&[(String, Json)]>) = (None, None);
    for (key, v) in fields(name, v)? {
        match key.as_str() {
            "follow" if play => follow = v.as_bool(),
            "follow" => return Err(fault(name, "hearts and magic do not move this screen: it has no follow")),
            "pieces" => pieces = v.as_obj(),
            _ => return Err(fault(name, &format!("unknown key {key}"))),
        }
    }
    if play && follow.is_none() {
        return Err(fault(name, "needs follow, true or false"));
    }
    let follow: bool = follow.unwrap_or(false);
    let moves: &[f64] = if follow { FOLLOW_MOVES } else { NO_MOVES };
    let mut out: Screen = Screen::default();
    for (piece, v) in pieces.ok_or_else(|| fault(name, "needs pieces, an object"))? {
        let at: String = format!("{name} {piece}");
        if let Some(i) = ICONS.iter().position(|p| p == piece) {
            out.icons[i] = Some(place(&at, v, ICON_BOX, moves)?);
        } else if let Some(i) = NUMBERS.iter().position(|p| p == piece) {
            out.numbers[i] = Some(place(&at, v, NUMBER_BOX, moves)?);
        } else if piece == PLAY_TIME {
            out.play_time = Some(place(&at, v, PLAY_TIME_BOX, moves)?);
        } else {
            return Err(fault(&at, "unknown piece"));
        }
    }
    Ok((follow, out))
}

pub fn parse(text: &str) -> Res<Layout> {
    let doc: Json = json::parse(text)?;
    let top: &[(String, Json)] = fields("file", &doc)?;
    if doc.get(OLD_TOP).is_some() {
        return Err(fault("file", "this is the old form, with play on top, and the build needs the one with flair on top and all six screens"));
    }
    if let Some((name, _)) = top.iter().find(|(name, _)| name != ELEMENT) {
        return Err(fault(name, "unknown element"));
    }
    let screens: &Json = doc.get(ELEMENT).ok_or_else(|| fault("file", "needs flair, an object"))?;
    let mut got: [Option<(bool, Screen)>; 6] = [None; 6];
    for (name, v) in fields(ELEMENT, screens)? {
        let i: usize = SCREENS.iter().position(|s| s == name).ok_or_else(|| fault(name, "unknown screen"))?;
        got[i] = Some(screen(name, v)?);
    }
    if let Some(i) = got.iter().position(Option::is_none) {
        return Err(fault(SCREENS[i], "this screen is required"));
    }
    let [normal, pro, master, pause, game_over, the_end] = got.map(Option::unwrap_or_default);
    for (name, own) in PLAY.into_iter().zip([normal, pro, master]) {
        if own != normal {
            return Err(fault(name, "differs from normal, and the mod shows one row for normal, pro and master"));
        }
    }
    Ok(Layout { follow: normal.0, play: normal.1, pause: pause.1, game_over: game_over.1, the_end: the_end.1 })
}

pub fn shipped() -> Res<Layout> {
    parse(SHIPPED)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32, y: f32, size: f32) -> Option<Place> {
        Some(Place { x, y, size })
    }

    fn refusal(text: &str) -> String {
        parse(text).expect_err(&format!("a wrong layout was accepted: {text}")).to_string()
    }

    fn file(own: &[(&str, &str)]) -> String {
        let mut rows: Vec<String> = Vec::new();
        for s in SCREENS {
            let empty: &str = if PLAY.contains(&s) { r#"{"follow": true, "pieces": {}}"# } else { r#"{"pieces": {}}"# };
            match own.iter().find(|o| o.0 == s).map_or(empty, |o| o.1) {
                "" => continue,
                body => rows.push(format!(r#""{s}": {body}"#)),
            }
        }
        format!(r#"{{"flair": {{{}}}}}"#, rows.join(", "))
    }

    fn with_piece(screen: &str, follow: bool, piece: &str, v: &str) -> String {
        if !PLAY.contains(&screen) {
            return file(&[(screen, &format!(r#"{{"pieces": {{"{piece}": {v}}}}}"#))]);
        }
        let body: String = format!(r#"{{"follow": {follow}, "pieces": {{"{piece}": {v}}}}}"#);
        file(&PLAY.map(|s| (s, body.as_str())))
    }

    #[test]
    fn feat_the_shipped_layout_holds_the_places_the_user_saved() {
        let row: Screen = Screen {
            icons: [at(-1917.0, -1053.0, 48.0), at(-1746.0, -1053.0, 48.0), at(-1576.0, -1053.0, 48.0)],
            numbers: [at(-1855.0, -1053.0, 52.0), at(-1684.0, -1053.0, 52.0), at(-1514.0, -1053.0, 52.0)],
            play_time: at(-1385.0, -1053.0, 52.0),
        };
        assert_eq!(shipped().unwrap(), Layout { follow: false, play: row, pause: row, game_over: row, the_end: row });
    }

    #[test]
    fn feat_every_screen_has_places_of_its_own_and_play_time_too() {
        for follow in [true, false] {
            let play: String = format!(r#"{{"pieces": {{"play_time": {{"x": 1, "y": 2.5, "size": 16}}}}, "follow": {follow}}}"#);
            let own = |y: u32| format!(r#"{{"pieces": {{"play_time": {{"x": 1, "y": {y}, "size": 16}}}}}}"#);
            let (pause, game_over, the_end): (String, String, String) = (own(3), own(4), own(5));
            let mut rows: Vec<(&str, &str)> = PLAY.map(|s| (s, play.as_str())).to_vec();
            rows.extend([("pause", pause.as_str()), ("game_over", game_over.as_str()), ("the_end", the_end.as_str())]);
            let want = |y: f32| Screen { play_time: at(1.0, y, 16.0), ..Screen::default() };
            assert_eq!(parse(&file(&rows)).unwrap(), Layout { follow, play: want(2.5), pause: want(3.0), game_over: want(4.0), the_end: want(5.0) });
        }
    }

    #[test]
    fn feat_a_layout_with_a_wrong_name_or_value_is_refused_by_screen_and_piece() {
        let old: &str = "file: this is the old form, with play on top, and the build needs the one with flair on top and all six screens";
        let no_follow: &str = "hearts and magic do not move this screen: it has no follow";
        let mut cases: Vec<(String, String)> = [
            (r#"{"pause": {}, "play": {}}"#.to_string(), old),
            ("[]".to_string(), "file: expected an object, found array"),
            ("{}".to_string(), "file: needs flair, an object"),
            (r#"{"flair": 3}"#.to_string(), "flair: expected an object, found number"),
            (r#"{"flair": {}, "scores": {}}"#.to_string(), "scores: unknown element"),
            (r#"{"flair": {"title": {}}}"#.to_string(), "title: unknown screen"),
            (file(&[("pro", "3")]), "pro: expected an object, found number"),
            (file(&[("pause", r#"{"pieces": {}, "size": 3}"#)]), "pause: unknown key size"),
            (file(&[("the_end", "{}")]), "the_end: needs pieces, an object"),
            (file(&[("game_over", r#"{"pieces": []}"#)]), "game_over: needs pieces, an object"),
            (with_piece("pause", false, "hearts", "{}"), "pause hearts: unknown piece"),
            (with_piece("normal", true, "difficulty", r#"{"x": 0, "y": 0, "size": 52, "w": 1}"#), "normal difficulty: unknown key w"),
            (with_piece("pause", false, "difficulty", r#"{"x": 0, "size": 52}"#), "pause difficulty: needs x, y and size"),
            (with_piece("pause", false, "difficulty", r#"{"x": "0", "y": 0, "size": 52}"#), "pause difficulty: x is not a number"),
            (with_piece("the_end", false, "game_overs", r#"{"x": 0, "y": 0, "size": 15.9}"#), "the_end game_overs: size 15.9 is outside 16..400"),
            (with_piece("game_over", false, "randomness_icon", r#"{"x": 0, "y": 0, "size": 401}"#), "game_over randomness_icon: size 401 is outside 16..400"),
            (with_piece("pause", false, "play_time", "7"), "pause play_time: expected an object, found number"),
        ]
        .map(|(text, want)| (text, want.to_string()))
        .to_vec();
        for s in SCREENS {
            cases.push((file(&[(s, "")]), format!("{s}: this screen is required")));
            if PLAY.contains(&s) {
                cases.push((file(&[(s, r#"{"pieces": {}}"#)]), format!("{s}: needs follow, true or false")));
                cases.push((file(&[(s, r#"{"follow": 1, "pieces": {}}"#)]), format!("{s}: needs follow, true or false")));
            } else {
                cases.push((file(&[(s, r#"{"follow": false, "pieces": {}}"#)]), format!("{s}: {no_follow}")));
            }
        }
        let mut wrong: Vec<String> = Vec::new();
        for (text, want) in cases {
            let got: String = parse(&text).map_or_else(|e| e.to_string(), |_| "accepted".to_string());
            if got != format!("flair layout: {want}") {
                wrong.push(format!("{text}\n  want {want}\n  got {got}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        assert!(parse(&with_piece("pause", false, "difficulty", r#"{"x": 0, "x": 1, "y": 0, "size": 52}"#)).is_err());
    }

    #[test]
    fn feat_normal_pro_and_master_that_differ_are_refused() {
        let same: &str = r#"{"follow": true, "pieces": {"difficulty": {"x": 0, "y": 0, "size": 52}}}"#;
        let others: [&str; 3] = [
            r#"{"follow": false, "pieces": {"difficulty": {"x": 0, "y": 0, "size": 52}}}"#,
            r#"{"follow": true, "pieces": {"difficulty": {"x": 0, "y": 0.01, "size": 52}}}"#,
            r#"{"follow": true, "pieces": {}}"#,
        ];
        assert!(parse(&file(&PLAY.map(|s| (s, same)))).is_ok());
        for other in others {
            for (name, rows) in [("pro", [same, other, same]), ("master", [same, same, other])] {
                let text: String = file(&[(PLAY[0], rows[0]), (PLAY[1], rows[1]), (PLAY[2], rows[2])]);
                assert_eq!(refusal(&text), format!("flair layout: {name}: differs from normal, and the mod shows one row for normal, pro and master"), "{text}");
            }
        }
    }

    #[test]
    fn feat_a_piece_may_touch_the_edge_of_the_screen_and_not_cross_it() {
        let rows: [(&str, bool, &str, [f64; 2], [f64; 2]); 8] = [
            ("pause", false, "randomness_icon", [-1920.0, 1820.0], [-1030.0, 1030.0]),
            ("pause", false, "randomness", [-1920.0, 1770.0], [-1045.0, 1045.0]),
            ("the_end", false, "play_time", [-1920.0, 1678.0], [-1045.0, 1045.0]),
            ("normal", true, "randomness_icon", [-1920.0, 1820.0], [-942.0, 998.0]),
            ("normal", true, "randomness", [-1920.0, 1770.0], [-957.0, 1013.0]),
            ("normal", true, "play_time", [-1920.0, 1678.0], [-957.0, 1013.0]),
            ("normal", false, "randomness_icon", [-1920.0, 1820.0], [-1030.0, 1030.0]),
            ("normal", false, "play_time", [-1920.0, 1678.0], [-1045.0, 1045.0]),
        ];
        for (screen, follow, piece, xs, ys) in rows {
            let text = |x: f64, y: f64| with_piece(screen, follow, piece, &format!(r#"{{"x": {x}, "y": {y}, "size": 100}}"#));
            for (i, out) in [-1.0, 1.0].into_iter().enumerate() {
                assert!(parse(&text(xs[i], 0.0)).is_ok(), "{screen} {piece} x {}", xs[i]);
                assert!(parse(&text(0.0, ys[i])).is_ok(), "{screen} {piece} y {}", ys[i]);
                for crossed in [text(xs[i] + out, 0.0), text(0.0, ys[i] + out)] {
                    assert_eq!(refusal(&crossed), format!("flair layout: {screen} {piece}: leaves the screen"), "{crossed}");
                }
            }
        }
    }

    #[test]
    fn feat_a_place_the_page_saved_at_the_edge_is_accepted() {
        let icon = |x: f64, y: f64| with_piece("normal", true, "randomness_icon", &format!(r#"{{"x": {x}, "y": {y}, "size": 48.28}}"#));
        assert_eq!(parse(&icon(0.0, 1023.86)).unwrap().play.icons[0], at(0.0, 1023.86, 48.28));
        assert_eq!(parse(&icon(1871.720005, 0.0)).unwrap().play.icons[0], at(1871.72, 0.0, 48.28));
        for crossed in [icon(0.0, 1023.861), icon(1871.721, 0.0)] {
            assert_eq!(refusal(&crossed), "flair layout: normal randomness_icon: leaves the screen", "{crossed}");
        }
    }
}
