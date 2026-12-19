use std::collections::BTreeSet as Set;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clip {
    pub name: String,
    pub has: bool,
}

fn is_name(b: &[u8]) -> bool {
    !b.is_empty() && b.iter().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b':' | b'.' | b'-'))
}

pub fn clip_names(asb: &[u8]) -> Set<String> {
    asb.split(|&c| c == 0).filter(|s| is_name(s)).filter_map(|s| String::from_utf8(s.to_vec()).ok()).collect()
}

pub fn has_clip(asb: &[u8], name: &str) -> bool {
    !name.is_empty() && asb.split(|&c| c == 0).any(|s| s == name.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASB: &[u8] = b"ASB \0\0Run\0Run_Lp\0\0Wait\0 not a name\0Turn_L90\0";

    #[test]
    fn a_clip_is_an_exact_whole_name_in_the_string_table() {
        assert!(has_clip(ASB, "Run") && has_clip(ASB, "Wait") && has_clip(ASB, "Run_Lp"));
        assert!(!has_clip(ASB, "Walk") && !has_clip(ASB, "Turn") && !has_clip(ASB, "Ru") && !has_clip(ASB, "un"));
        assert!(!has_clip(ASB, "") && !has_clip(ASB, "not a name"));
    }

    #[test]
    fn the_names_are_the_whole_zero_ended_words_and_only_those() {
        let n: Set<String> = clip_names(ASB);
        let got: Vec<&str> = n.iter().map(String::as_str).collect();
        assert_eq!(got, ["Run", "Run_Lp", "Turn_L90", "Wait"]);
    }
}
