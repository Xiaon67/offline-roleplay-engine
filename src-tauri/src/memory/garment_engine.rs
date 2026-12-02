use aho_corasick::AhoCorasickBuilder;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum BodyZone {
    #[serde(alias = "HEAD_AND_HALO", alias = "head_and_halo")]
    HeadCrown,
    #[serde(alias = "NECK_AND_THROAT", alias = "neck_and_throat")]
    NeckThroat,
    #[serde(alias = "UPPER_TORSO_AND_BUST", alias = "upper_torso_and_bust")]
    UpperTorsoBust,
    #[serde(alias = "MIDRIFF_AND_WAIST", alias = "midriff_and_waist")]
    MidriffWaist,
    #[serde(alias = "HIPS_AND_PELVIS", alias = "hips_and_pelvis")]
    HipsPelvis,
    #[serde(alias = "ARMS_AND_HANDS", alias = "arms_and_hands")]
    ArmsHands,
    #[serde(alias = "LEGS_AND_FEET", alias = "legs_and_feet")]
    LegsThighs,
    FeetFootwear,
    GeneralAccessory,
}

impl BodyZone {
    pub fn somatic_bare_description(&self) -> &'static str {
        match self {
            Self::HeadCrown => "Uncovered head and hair",
            Self::NeckThroat => "Bare neck, throat, and collarbone",
            Self::UpperTorsoBust => "Bare chest, breasts, and upper torso skin",
            Self::MidriffWaist => "Bare midriff, waist, and stomach",
            Self::HipsPelvis => "Completely bare hips, pelvis, and lower half",
            Self::ArmsHands => "Completely bare arms, forearms, wrists, and hands",
            Self::LegsThighs => "Bare thighs, legs, and calves",
            Self::FeetFootwear => "Bare feet and ankles",
            Self::GeneralAccessory => "Unadorned skin",
        }
    }

    pub fn classify_from_name(name: &str) -> Self {
        let s = name.to_lowercase();
        if s.contains("glove") || s.contains("sleeve") || s.contains("cuff") || s.contains("gauntlet") {
            Self::ArmsHands
        } else if s.contains("collar") || s.contains("choker") || s.contains("brooch") || s.contains("necklace") || s.contains("scarf") || s.contains("tie") {
            Self::NeckThroat
        } else if s.contains("boot") || s.contains("heel") || s.contains("shoe") || s.contains("sandal") || s.contains("sock") || s.contains("sneaker") || s.contains("slipper") {
            Self::FeetFootwear
        } else if s.contains("thong") || s.contains("panty") || s.contains("panties") || s.contains("skirt") || s.contains("trouser") || s.contains("jeans") || s.contains("shorts") || s.contains("pants") || s.contains("hips") || s.contains("underwear") {
            Self::HipsPelvis
        } else if s.contains("stocking") || s.contains("thigh") || s.contains("legging") || s.contains("garter") {
            Self::LegsThighs
        } else if s.contains("corset") || s.contains("belt") || s.contains("waist") || s.contains("midriff") || s.contains("sash") {
            Self::MidriffWaist
        } else if s.contains("halo") || s.contains("veil") || s.contains("tiara") || s.contains("crown") || s.contains("hat") || s.contains("ribbon") || s.contains("glasses") || s.contains("hairpin") {
            Self::HeadCrown
        } else if s.contains("bodysuit") || s.contains("leotard") || s.contains("dress") || s.contains("gown") || s.contains("bra") || s.contains("shirt") || s.contains("blouse") || s.contains("jacket") || s.contains("coat") || s.contains("cloak") || s.contains("cape") || s.contains("robe") || s.contains("kimono") || s.contains("tunic") || s.contains("hoodie") || s.contains("sweater") || s.contains("vest") || s.contains("top") {
            Self::UpperTorsoBust
        } else {
            Self::GeneralAccessory
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", content = "detail", rename_all = "snake_case")]
pub enum GarmentState {
    Worn,
    Displaced(String),
    Damaged(String),
    Removed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GarmentSlot {
    pub id: String,
    pub name: String,
    pub head_nouns: Vec<String>,
    pub zone: BodyZone,
    pub sensory_clause: Option<String>,
    pub state: GarmentState,
    pub updated_at_turn: u32,
}

impl GarmentSlot {
    pub fn new(id: impl Into<String>, name: &str, full_wardrobe_prose: &str) -> Self {
        let head_nouns = Self::extract_head_nouns(name);
        let sensory_clause = Self::match_clause_from_prose(full_wardrobe_prose, &head_nouns);
        Self {
            id: id.into(),
            name: name.trim().to_string(),
            head_nouns,
            zone: BodyZone::classify_from_name(name),
            sensory_clause,
            state: GarmentState::Worn,
            updated_at_turn: 0,
        }
    }

    pub fn extract_head_nouns(item_name: &str) -> Vec<String> {
        const STOP: &[&str] = &[
            "a", "an", "the", "with", "and", "of", "in", "on", "to", "for", "at", "by",
            "skin-tight", "delicate", "small", "large", "long", "short", "thin", "thick",
            "high-cut", "elbow-length", "plunging", "fitted", "white", "black", "gold", "silver",
        ];
        let clean: String = item_name
            .to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() || c.is_whitespace() { c } else { ' ' })
            .collect();

        let tokens: Vec<&str> = clean
            .split_whitespace()
            .filter(|w| w.len() >= 3 && !STOP.contains(w))
            .collect();

        let mut out: Vec<String> = tokens.iter().map(|s| (*s).to_string()).collect();
        if tokens.len() >= 2 {
            out.push(format!("{} {}", tokens[tokens.len() - 2], tokens[tokens.len() - 1]));
        }
        out.sort();
        out.dedup();
        out
    }

    pub fn match_clause_from_prose(prose: &str, head_nouns: &[String]) -> Option<String> {
        for raw_sentence in prose.split(|c| c == '.' || c == '!') {
            let s = raw_sentence.trim();
            if s.len() < 12 {
                continue;
            }
            let lower = s.to_lowercase();
            if head_nouns.iter().any(|n| n.len() >= 4 && lower.contains(n)) {
                return Some(format!("{}.", s));
            }
        }
        None
    }
}

fn escape_xml_attr(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub struct DeterministicGarmentEngine;

impl DeterministicGarmentEngine {
    /// Compiles the Formal Negative Inhibition XML Block for Zone 2 (Depth-1).
    pub fn compile_inhibition_xml(actor_name: &str, turn_index: u32, slots: &[GarmentSlot]) -> String {
        let mut worn_lines = Vec::new();
        let mut modified_lines = Vec::new();
        let mut exposed_lines = Vec::new();
        let mut absent_names = Vec::new();
        let safe_actor_attr = escape_xml_attr(actor_name);

        for slot in slots {
            match &slot.state {
                GarmentState::Worn => {
                    let desc = slot
                        .sensory_clause
                        .as_deref()
                        .unwrap_or("Intact and worn in place.");
                    worn_lines.push(format!("    - [{:?} | WORN]: {} — {}", slot.zone, slot.name, desc));
                }
                GarmentState::Displaced(detail) => {
                    modified_lines.push(format!(
                        "    - [{:?} | DISPLACED]: {} — State: {} -> Partially exposing {}.",
                        slot.zone,
                        slot.name,
                        detail,
                        slot.zone.somatic_bare_description().to_lowercase()
                    ));
                }
                GarmentState::Damaged(detail) => {
                    modified_lines.push(format!(
                        "    - [{:?} | DAMAGED]: {} — State: {} -> Exposing {}.",
                        slot.zone,
                        slot.name,
                        detail,
                        slot.zone.somatic_bare_description().to_lowercase()
                    ));
                }
                GarmentState::Removed => {
                    exposed_lines.push(format!(
                        "    - [{:?} | BARE_SKIN]: {}. (Replaced removed item: {}).",
                        slot.zone,
                        slot.zone.somatic_bare_description(),
                        slot.name
                    ));
                    absent_names.push(format!("\"{}\"", escape_xml_attr(&slot.name)));
                }
            }
        }

        let mut xml = format!(
            "<sartorial_and_somatic_state actor=\"{}\" turn=\"{}\">\n",
            safe_actor_attr, turn_index
        );

        if worn_lines.is_empty() && modified_lines.is_empty() {
            xml.push_str("  <currently_worn_layers>NONE — Actor is completely unclothed / bare skin.</currently_worn_layers>\n");
        } else {
            if !worn_lines.is_empty() {
                xml.push_str("  <currently_worn_layers>\n");
                xml.push_str(&worn_lines.join("\n"));
                xml.push_str("\n  </currently_worn_layers>\n");
            }
            if !modified_lines.is_empty() {
                xml.push_str("  <modified_or_displaced_layers>\n");
                xml.push_str(&modified_lines.join("\n"));
                xml.push_str("\n  </modified_or_displaced_layers>\n");
            }
        }

        if !exposed_lines.is_empty() {
            xml.push_str("  <exposed_somatic_zones>\n");
            xml.push_str(&exposed_lines.join("\n"));
            xml.push_str("\n  </exposed_somatic_zones>\n");
            xml.push_str(&format!(
                "  <inhibited_garments directive=\"STRICT_SUPPRESSION\">\n\
                 \x20   absent_items: [{}]\n\
                 \x20   rule: \"Items in absent_items were removed earlier. Never depict {} wearing, touching, or adjusting them. Refer exclusively to the corresponding [BARE_SKIN] zone.\"\n\
                 \x20 </inhibited_garments>\n",
                absent_names.join(", "),
                safe_actor_attr
            ));
        }

        xml.push_str("</sartorial_and_somatic_state>");
        xml
    }

    fn is_word_boundary(text: &str, start: usize, end: usize) -> bool {
        let before_ok = text[..start]
            .chars()
            .next_back()
            .map(|c| !c.is_alphanumeric())
            .unwrap_or(true);
        let after_ok = text[end..]
            .chars()
            .next()
            .map(|c| !c.is_alphanumeric())
            .unwrap_or(true);
        before_ok && after_ok
    }

    fn contains_word_phrase(haystack: &str, phrase: &str) -> bool {
        let mut start = 0usize;
        while let Some(pos) = haystack[start..].find(phrase) {
            let abs_start = start + pos;
            let abs_end = abs_start + phrase.len();
            if Self::is_word_boundary(haystack, abs_start, abs_end) {
                return true;
            }
            start = abs_end;
        }
        false
    }

    /// Scans action prose clauses for garment state transitions without an LLM call.
    pub fn apply_clause_fsm(prose: &str, slots: &mut [GarmentSlot], current_turn: u32) -> bool {
        if slots.is_empty() || prose.trim().is_empty() {
            return false;
        }
        static SENTENCE_RE: OnceLock<Regex> = OnceLock::new();
        static CLAUSE_SPLIT_RE: OnceLock<Regex> = OnceLock::new();
        let sent_re = SENTENCE_RE.get_or_init(|| Regex::new(r"[^.!?\n]+[.!?\n]*").unwrap());
        let splitter = CLAUSE_SPLIT_RE.get_or_init(|| {
            Regex::new(r"(?i)(?:[.;!?\n]+|,\s+(?:and|then|while|as|before)\s+)").unwrap()
        });

        let normalized = prose
            .replace(['\u{2019}', '\u{2018}'], "'")
            .replace(['\u{201C}', '\u{201D}'], "\"");

        let mut mutated = false;
        for sent_m in sent_re.find_iter(&normalized) {
            let sentence = sent_m.as_str().trim();
            if sentence.is_empty() || sentence.contains('?') {
                continue;
            }
            for raw_clause in splitter.split(sentence) {
                let clause = raw_clause.replace('*', "").trim().to_lowercase();
                if clause.len() < 6 || Self::has_negation_guard(&clause) {
                    continue;
                }

                let Some(target_state) = Self::detect_verb_transition(&clause) else {
                    continue;
                };

                for slot in slots.iter_mut() {
                    if slot.head_nouns.is_empty() {
                        continue;
                    }
                    if let Ok(ac) = AhoCorasickBuilder::new()
                        .ascii_case_insensitive(true)
                        .build(&slot.head_nouns)
                    {
                        if ac.find_overlapping_iter(&clause).any(|m| Self::is_word_boundary(&clause, m.start(), m.end()))
                            && slot.state != target_state
                        {
                            slot.state = target_state.clone();
                            slot.updated_at_turn = current_turn;
                            mutated = true;
                        }
                    }
                }
            }
        }
        mutated
    }

    fn has_negation_guard(clause: &str) -> bool {
        const NEG: &[&str] = &[
            "not ", "n't ", "never ", "without ", "refuses to ", "refused to ",
            "stops from ", "almost ", "nearly ", "imagines ", "imagined ",
        ];
        NEG.iter().any(|n| clause.contains(n)) || Self::contains_word_phrase(clause, "no")
    }

    fn detect_verb_transition(clause: &str) -> Option<GarmentState> {
        let non_garment_drop = clause.contains("dropped her hands")
            || clause.contains("drops her hands")
            || clause.contains("dropped her gaze")
            || clause.contains("drops her gaze");

        const REMOVE: &[&str] = &[
            "takes off", "took off", "take off", "peels off", "peeled off", "strips off",
            "stripped off", "slides off", "slid off", "pulls off", "pulled off", "discards",
            "discarded", "sheds", "kicks off", "removes her", "removed her", "removes his", "removed his",
        ];
        if REMOVE.iter().any(|p| Self::contains_word_phrase(clause, p))
            || (!non_garment_drop
                && (Self::contains_word_phrase(clause, "drops her")
                    || Self::contains_word_phrase(clause, "dropped her")))
        {
            return Some(GarmentState::Removed);
        }

        const DAMAGE: &[(&str, &str)] = &[
            ("rips open", "ripped open"),
            ("ripped open", "ripped open"),
            ("tears open", "torn open"),
            ("torn open", "torn open"),
            ("shreds", "shredded"),
            ("snaps the", "snapped apart"),
        ];
        for (pat, detail) in DAMAGE {
            if Self::contains_word_phrase(clause, pat) {
                return Some(GarmentState::Damaged((*detail).to_string()));
            }
        }

        const DISPLACE: &[(&str, &str)] = &[
            ("pulls aside", "pulled aside"),
            ("pulled aside", "pulled aside"),
            ("pushes aside", "pushed aside"),
            ("hikes up", "hiked up"),
            ("hiked up", "hiked up"),
            ("pulls down", "pulled down"),
            ("pulled down", "pulled down"),
            ("unzips", "unzipped and open"),
            ("unbuttons", "unbuttoned and open"),
            ("unfastens", "unfastened"),
            ("unclasps", "unclasped"),
            ("slips off her shoulder", "slipped off the shoulder"),
        ];
        for (pat, detail) in DISPLACE {
            if Self::contains_word_phrase(clause, pat) {
                return Some(GarmentState::Displaced((*detail).to_string()));
            }
        }

        const RESTORE: &[&str] = &[
            "puts on", "put on", "slips back into", "zips up", "buttons up", "fastens back",
        ];
        if RESTORE.iter().any(|p| Self::contains_word_phrase(clause, p)) {
            return Some(GarmentState::Worn);
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_classify_footwear_and_inhibition_xml_escaping() {
        assert_eq!(BodyZone::classify_from_name("Thigh-high leather boots"), BodyZone::FeetFootwear);
        assert_eq!(BodyZone::classify_from_name("Crimson velvet cloak"), BodyZone::UpperTorsoBust);

        let mut slots = vec![
            GarmentSlot::new("g1", "Silk gloves", "Her hands are covered in silk gloves."),
            GarmentSlot::new("g2", "Top", ""),
        ];
        slots[0].state = GarmentState::Removed;

        let xml = DeterministicGarmentEngine::compile_inhibition_xml("Aria \"The Mage\"", 3, &slots);
        assert!(xml.contains("actor=\"Aria &quot;The Mage&quot;\""));
        assert!(xml.contains("[BARE_SKIN]"));
        assert!(xml.contains("absent_items: [\"Silk gloves\"]"));
    }

    #[test]
    fn test_clause_fsm_word_boundaries_and_negation() {
        let mut slots = vec![GarmentSlot::new("g1", "Silk top", "")];
        assert!(!DeterministicGarmentEngine::apply_clause_fsm(
            "She stops and doesn\u{2019}t take off her top. Did she take off her top?",
            &mut slots,
            1,
        ));
        assert_eq!(slots[0].state, GarmentState::Worn);

        assert!(DeterministicGarmentEngine::apply_clause_fsm(
            "She unbuttons her silk top.",
            &mut slots,
            2,
        ));
        assert!(matches!(slots[0].state, GarmentState::Displaced(_)));
    }
}
