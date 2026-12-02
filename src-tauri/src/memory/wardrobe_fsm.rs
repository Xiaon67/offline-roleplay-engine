use aho_corasick::AhoCorasickBuilder;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BodyZone {
    HeadAndHalo,
    NeckAndThroat,
    UpperTorsoAndBust,
    MidriffAndWaist,
    HipsAndPelvis,
    ArmsAndHands,
    LegsAndFeet,
    GeneralAccessory,
}

impl BodyZone {
    pub fn exposed_anatomy_label(&self) -> &'static str {
        match self {
            Self::HeadAndHalo => "head and hair",
            Self::NeckAndThroat => "bare neck and collarbone",
            Self::UpperTorsoAndBust => "bare chest and breasts",
            Self::MidriffAndWaist => "bare midriff and stomach",
            Self::HipsAndPelvis => "bare hips, pelvis, and lower half",
            Self::ArmsAndHands => "bare arms and hands",
            Self::LegsAndFeet => "bare legs and feet",
            Self::GeneralAccessory => "unadorned skin",
        }
    }

    pub fn infer_from_item_name(item: &str) -> Self {
        let lower = item.to_lowercase();
        if lower.contains("glove")
            || lower.contains("sleeve")
            || lower.contains("gauntlet")
            || lower.contains("wrist")
            || lower.contains("bracelet")
        {
            Self::ArmsAndHands
        } else if lower.contains("collar")
            || lower.contains("choker")
            || lower.contains("necklace")
            || lower.contains("throat")
            || lower.contains("brooch")
            || lower.contains("scarf")
            || lower.contains("tie")
        {
            Self::NeckAndThroat
        } else if lower.contains("thong")
            || lower.contains("panties")
            || lower.contains("skirt")
            || lower.contains("hip")
            || lower.contains("pants")
            || lower.contains("trousers")
            || lower.contains("jeans")
            || lower.contains("shorts")
            || lower.contains("underwear")
        {
            Self::HipsAndPelvis
        } else if lower.contains("boot")
            || lower.contains("shoe")
            || lower.contains("stocking")
            || lower.contains("thigh")
            || lower.contains("sock")
            || lower.contains("heel")
            || lower.contains("sandal")
            || lower.contains("sneaker")
        {
            Self::LegsAndFeet
        } else if lower.contains("halo")
            || lower.contains("crown")
            || lower.contains("tiara")
            || lower.contains("hat")
            || lower.contains("veil")
            || lower.contains("glasses")
            || lower.contains("ribbon")
            || lower.contains("hairpin")
        {
            Self::HeadAndHalo
        } else if lower.contains("corset")
            || lower.contains("midriff")
            || lower.contains("belt")
            || lower.contains("waist")
            || lower.contains("sash")
        {
            Self::MidriffAndWaist
        } else if lower.contains("bodysuit")
            || lower.contains("leotard")
            || lower.contains("bra")
            || lower.contains("shirt")
            || lower.contains("top")
            || lower.contains("dress")
            || lower.contains("gown")
            || lower.contains("jacket")
            || lower.contains("coat")
            || lower.contains("cloak")
            || lower.contains("cape")
            || lower.contains("robe")
            || lower.contains("kimono")
            || lower.contains("tunic")
            || lower.contains("hoodie")
            || lower.contains("blouse")
            || lower.contains("sweater")
            || lower.contains("vest")
        {
            Self::UpperTorsoAndBust
        } else {
            Self::GeneralAccessory
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", content = "detail", rename_all = "snake_case")]
pub enum GarmentStatus {
    Worn,
    Displaced(String), // e.g., "pulled aside", "unbuttoned", "lowered to waist"
    Damaged(String),   // e.g., "torn open", "ripped", "soaked"
    Removed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GarmentSlot {
    pub slot_id: String,
    pub canonical_name: String,       // e.g., "Long white elbow-length gloves"
    pub noun_anchors: Vec<String>,    // e.g., ["gloves", "white gloves", "elbow gloves"]
    pub body_zone: BodyZone,
    pub sensory_clause: Option<String>, // Matched sentence from wardrobe_prose
    pub status: GarmentStatus,
    pub last_mutated_turn: u32,
}

impl GarmentSlot {
    /// Initializes a GarmentSlot from an itemized attire string and automatically binds
    /// any matching sentence from `wardrobe_prose`.
    pub fn from_itemized_string(index: usize, item_name: &str, wardrobe_prose: &str) -> Self {
        let anchors = Self::extract_noun_anchors(item_name);
        let matched_clause = Self::find_matching_clause(wardrobe_prose, &anchors);
        Self {
            slot_id: format!("slot_{}", index),
            canonical_name: item_name.trim().to_string(),
            noun_anchors: anchors,
            body_zone: BodyZone::infer_from_item_name(item_name),
            sensory_clause: matched_clause,
            status: GarmentStatus::Worn,
            last_mutated_turn: 0,
        }
    }

    /// Initializes a list of GarmentSlots from a slice of item strings and wardrobe prose.
    pub fn from_list(items: &[String], wardrobe_prose: &str) -> Vec<Self> {
        items
            .iter()
            .enumerate()
            .filter(|(_, item)| !item.trim().is_empty())
            .map(|(idx, item)| Self::from_itemized_string(idx, item, wardrobe_prose))
            .collect()
    }

    /// Initializes a list of GarmentSlots from a comma/semicolon/newline-separated string.
    pub fn from_comma_separated(text: &str, wardrobe_prose: &str) -> Vec<Self> {
        let items: Vec<String> = text
            .split(&[',', '\n', ';'][..])
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        Self::from_list(&items, wardrobe_prose)
    }

    pub fn extract_noun_anchors(item_name: &str) -> Vec<String> {
        let stop_words = [
            "a", "an", "the", "with", "and", "of", "in", "on", "at", "to", "from",
            "skin-tight", "delicate", "small", "large", "long", "short", "thin", "thick",
            "high-cut", "elbow-length", "plunging", "fitted", "dark", "light",
            "white", "black", "gold", "golden", "silver", "red", "blue", "green", "pink", "purple",
            "grey", "gray", "yellow", "orange", "brown", "translucent", "sheer", "mesh",
        ];
        let cleaned: String = item_name
            .to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() || c.is_whitespace() { c } else { ' ' })
            .collect();

        let words: Vec<&str> = cleaned
            .split_whitespace()
            .filter(|w| w.len() > 2 && !stop_words.contains(w))
            .collect();

        let mut anchors = Vec::new();
        for w in &words {
            anchors.push((*w).to_string());
        }
        if words.len() >= 2 {
            anchors.push(format!("{} {}", words[words.len() - 2], words[words.len() - 1]));
        }
        anchors.sort();
        anchors.dedup();
        anchors
    }

    pub fn find_matching_clause(wardrobe_prose: &str, anchors: &[String]) -> Option<String> {
        let mut best_clause: Option<(usize, String)> = None;

        for sentence in wardrobe_prose.split(|c| c == '.' || c == '!') {
            let trimmed = sentence.trim();
            if trimmed.len() < 15 {
                continue;
            }
            let lower = trimmed.to_lowercase();
            let matches_count = anchors.iter().filter(|a| a.len() >= 3 && lower.contains(a.as_str())).count();
            if matches_count > 0 {
                if let Some((best_count, _)) = &best_clause {
                    if matches_count > *best_count {
                        best_clause = Some((matches_count, format!("{}.", trimmed)));
                    }
                } else {
                    best_clause = Some((matches_count, format!("{}.", trimmed)));
                }
            }
        }
        best_clause.map(|(_, clause)| clause)
    }
}

pub struct WardrobeMutationEngine;

impl WardrobeMutationEngine {
    /// 1. Parses explicit piggyback tags from `<thought>` or dialogue if present:
    /// Format: `@ATTIRE: char.gloves=removed | char.bodysuit=displaced(pulled aside at hips)`
    /// Applies all mutations to garment slots and strips all `@ATTIRE:...` tags completely.
    pub fn apply_piggyback_tag(
        raw_text: &str,
        char_slots: &mut Vec<GarmentSlot>,
        user_slots: &mut Vec<GarmentSlot>,
        current_turn: u32,
    ) -> String {
        let mut clean_lines = Vec::new();

        for line in raw_text.lines() {
            let trimmed = line.trim();
            if let Some(pos) = trimmed.to_ascii_uppercase().find("@ATTIRE:") {
                let payload = &trimmed[pos + 8..];
                let payload_clean = if let Some(tag_idx) = payload.find('<') {
                    &payload[..tag_idx]
                } else {
                    payload
                };
                for directive in payload_clean.split('|') {
                    let d = directive.trim();
                    if !d.is_empty() {
                        Self::apply_single_directive(d, char_slots, user_slots, current_turn);
                    }
                }

                // If there was text before @ATTIRE: on the line, preserve it
                let before = trimmed[..pos].trim();
                let after = if let Some(tag_idx) = payload.find('<') {
                    payload[tag_idx..].trim()
                } else {
                    ""
                };
                let mut surviving = String::new();
                if !before.is_empty() {
                    surviving.push_str(before);
                }
                if !after.is_empty() {
                    if !surviving.is_empty() {
                        surviving.push(' ');
                    }
                    surviving.push_str(after);
                }
                if !surviving.is_empty() {
                    clean_lines.push(surviving);
                }
            } else {
                clean_lines.push(line.to_string());
            }
        }

        clean_lines.join("\n").trim().to_string()
    }

    fn apply_single_directive(
        directive: &str,
        char_slots: &mut Vec<GarmentSlot>,
        user_slots: &mut Vec<GarmentSlot>,
        current_turn: u32,
    ) {
        let Some((lhs, rhs)) = directive.split_once('=') else { return };
        let lhs = lhs.trim().to_lowercase();
        let rhs = rhs.trim();

        let is_user = lhs.starts_with("user.");
        let raw_item_key = if let Some(k) = lhs.strip_prefix("user.") {
            k.trim()
        } else if let Some(k) = lhs.strip_prefix("char.") {
            k.trim()
        } else {
            lhs.as_str()
        };

        let norm_item_key = raw_item_key.replace('_', " ").replace('-', " ");
        let norm_item_key = norm_item_key.trim();
        let target_slots = if is_user { user_slots } else { char_slots };
        let new_status = Self::parse_rhs_status(rhs);

        if matches!(norm_item_key, "all" | "everything" | "outfit" | "clothes" | "attire") {
            for slot in target_slots.iter_mut() {
                slot.status = new_status.clone();
                slot.last_mutated_turn = current_turn;
            }
            return;
        }

        let mut found = false;
        for slot in target_slots.iter_mut() {
            let canon_lower = slot.canonical_name.to_lowercase();
            let matches_key = (!norm_item_key.is_empty() && canon_lower.contains(norm_item_key))
                || slot.noun_anchors.iter().any(|a| {
                    a == norm_item_key
                        || a == raw_item_key
                        || norm_item_key.split_whitespace().any(|tok| tok == a)
                });
            if matches_key {
                slot.status = new_status.clone();
                slot.last_mutated_turn = current_turn;
                found = true;
            }
        }

        if !found && !norm_item_key.is_empty() {
            let slot_id = format!("dyn_slot_{}", target_slots.len());
            let canonical = norm_item_key.replace('.', " ");
            let capitalized = {
                let mut c = canonical.chars();
                match c.next() {
                    None => String::new(),
                    Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                }
            };
            let body_zone = BodyZone::infer_from_item_name(&capitalized);
            let anchors = GarmentSlot::extract_noun_anchors(&capitalized);
            target_slots.push(GarmentSlot {
                slot_id,
                canonical_name: capitalized,
                noun_anchors: if anchors.is_empty() {
                    vec![norm_item_key.to_string()]
                } else {
                    anchors
                },
                body_zone,
                sensory_clause: None,
                status: new_status,
                last_mutated_turn: current_turn,
            });
        }
    }

    fn parse_rhs_status(rhs: &str) -> GarmentStatus {
        let lower = rhs.trim().to_lowercase();
        if lower.starts_with("removed")
            || lower == "off"
            || lower.starts_with("off ")
            || lower.starts_with("off(")
            || lower.starts_with("discarded")
            || lower.starts_with("taken_off")
            || lower.starts_with("taken off")
            || lower.starts_with("stripped")
            || lower == "none"
            || lower == "naked"
        {
            GarmentStatus::Removed
        } else if lower.starts_with("worn")
            || lower.starts_with("put_on")
            || lower.starts_with("put on")
            || lower.starts_with("intact")
            || lower.starts_with("re-worn")
            || lower == "on"
            || lower.starts_with("dressed")
        {
            GarmentStatus::Worn
        } else if lower.starts_with("damaged")
            || lower.starts_with("torn")
            || lower.starts_with("ripped")
            || lower.starts_with("wet")
            || lower.starts_with("sweaty")
        {
            let detail = Self::extract_paren_detail(rhs).unwrap_or_else(|| rhs.to_string());
            GarmentStatus::Damaged(detail)
        } else if lower.starts_with("displaced")
            || lower.starts_with("open")
            || lower.starts_with("loosened")
        {
            let detail = Self::extract_paren_detail(rhs)
                .unwrap_or_else(|| "pulled aside / unfastened".to_string());
            GarmentStatus::Displaced(detail)
        } else {
            GarmentStatus::Displaced(rhs.to_string())
        }
    }

    fn extract_paren_detail(input: &str) -> Option<String> {
        let start = input.find('(')?;
        let end = input.rfind(')')?;
        if end > start + 1 {
            Some(input[start + 1..end].trim().to_string())
        } else {
            None
        }
    }

    /// 2. Deterministic Clause-Scoped Lexical Scanner (0 MB VRAM, < 0.15ms execution)
    /// Scans action spans from either the User's input turn or the Assistant's streaming output.
    pub fn scan_prose_for_mutations(
        prose: &str,
        slots: &mut [GarmentSlot],
        current_turn: u32,
    ) -> bool {
        if slots.is_empty() || prose.trim().is_empty() {
            return false;
        }
        let mut any_mutated = false;

        // Normalize curly apostrophes/quotes before clause analysis
        let normalized_prose = prose
            .replace(['\u{2019}', '\u{2018}'], "'")
            .replace(['\u{201C}', '\u{201D}'], "\"");

        // First split into sentences preserving '?' so questions are never treated as physical mutations
        static SENTENCE_RE: OnceLock<Regex> = OnceLock::new();
        static CLAUSE_RE: OnceLock<Regex> = OnceLock::new();
        let sent_re = SENTENCE_RE.get_or_init(|| Regex::new(r"[^.!?\n]+[.!?\n]*").unwrap());
        let clause_re = CLAUSE_RE.get_or_init(|| {
            Regex::new(r"(?i)(?:[.;!?\n]+|,\s+(?:and|then|while|before|as)\s+)").unwrap()
        });

        for sent_m in sent_re.find_iter(&normalized_prose) {
            let sentence = sent_m.as_str().trim();
            if sentence.is_empty() || sentence.contains('?') {
                continue;
            }
            for clause in clause_re.split(sentence) {
                let clean_clause = clause.replace('*', "").trim().to_lowercase();
                if clean_clause.len() < 6 || Self::is_negated_clause(&clean_clause) {
                    continue;
                }

                let Some(new_state) = Self::classify_clause_verb(&clean_clause) else {
                    continue;
                };

                for slot in slots.iter_mut() {
                    if Self::clause_mentions_slot(&clean_clause, slot) && slot.status != new_state {
                        slot.status = new_state.clone();
                        slot.last_mutated_turn = current_turn;
                        any_mutated = true;
                    }
                }
            }
        }

        any_mutated
    }

    fn is_negated_clause(clause: &str) -> bool {
        const NEGATIONS: &[&str] = &[
            "not ",
            "n't ",
            "never ",
            "without ",
            "refuses to ",
            "refused to ",
            "stops from ",
            "stopped from ",
            "instead of ",
            "almost ",
            "nearly ",
            "tries to ",
            "tried to ",
            "hesitates to ",
            "hesitated to ",
            "imagines ",
            "imagined ",
        ];
        if NEGATIONS.iter().any(|neg| clause.contains(neg)) {
            return true;
        }
        Self::contains_word_phrase(clause, "no")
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

    fn clause_mentions_slot(clause: &str, slot: &GarmentSlot) -> bool {
        if slot.noun_anchors.is_empty() {
            return false;
        }
        let mut expanded_anchors: Vec<String> = Vec::with_capacity(slot.noun_anchors.len() * 2);
        for anchor in &slot.noun_anchors {
            let a = anchor.trim();
            if a.is_empty() {
                continue;
            }
            expanded_anchors.push(a.to_string());
            if a.len() >= 5 && a.ends_with('s') && !a.ends_with("ss") {
                expanded_anchors.push(a[..a.len() - 1].to_string());
            }
        }
        let Ok(ac) = AhoCorasickBuilder::new()
            .ascii_case_insensitive(true)
            .build(&expanded_anchors)
        else {
            return false;
        };
        ac.find_overlapping_iter(clause)
            .any(|m| Self::is_word_boundary(clause, m.start(), m.end()))
    }

    fn classify_clause_verb(clause: &str) -> Option<GarmentStatus> {
        let has_non_garment_drop = clause.contains("dropped her hands")
            || clause.contains("drops her hands")
            || clause.contains("dropped his hands")
            || clause.contains("drops his hands")
            || clause.contains("dropped her gaze")
            || clause.contains("drops her gaze")
            || clause.contains("dropped his gaze")
            || clause.contains("drops his gaze")
            || clause.contains("dropped her eyes")
            || clause.contains("dropped his eyes")
            || clause.contains("dropped her voice");

        // Priority 1: Complete Removal Verbs
        const REMOVAL_PATTERNS: &[&str] = &[
            "takes off", "took off", "take off", "peels off", "peeled off", "peel off",
            "slips out of", "slipped out of", "strips off", "stripped off", "strip off",
            "slides off", "slid off", "slide off", "pulls off", "pulled off", "pull off",
            "discards", "discarded", "tosses aside", "tossed aside",
            "unbuckles and removes", "sheds", "kick off", "kicks off", "kicked off",
            "removes her", "removed her", "removes his", "removed his", "remove your", "removes your",
            "undressed", "stripped bare", "removes the", "removed the",
        ];
        if REMOVAL_PATTERNS.iter().any(|p| Self::contains_word_phrase(clause, p))
            || (!has_non_garment_drop
                && (Self::contains_word_phrase(clause, "drops")
                    || Self::contains_word_phrase(clause, "dropped")))
        {
            return Some(GarmentStatus::Removed);
        }

        // Priority 2: Damage / Destruction Verbs
        const DAMAGE_PATTERNS: &[(&str, &str)] = &[
            ("rips open", "ripped open"),
            ("ripped open", "ripped open"),
            ("tears open", "torn open"),
            ("torn open", "torn open"),
            ("shreds", "shredded"),
            ("snaps the", "snapped"),
            ("slices through", "sliced open"),
        ];
        for (pat, label) in DAMAGE_PATTERNS {
            if Self::contains_word_phrase(clause, pat) {
                return Some(GarmentStatus::Damaged((*label).to_string()));
            }
        }

        // Priority 3: Displacement / Partial Exposure Verbs
        const DISPLACE_PATTERNS: &[(&str, &str)] = &[
            ("pulls aside", "pulled aside"),
            ("pulled aside", "pulled aside"),
            ("pushes aside", "pushed aside"),
            ("tugs aside", "tugged aside"),
            ("hikes up", "hiked up"),
            ("hiked up", "hiked up"),
            ("pushes up", "pushed up"),
            ("pulls down", "pulled down"),
            ("pulled down", "pulled down"),
            ("tugs down", "tugged down"),
            ("unzips", "unzipped and open"),
            ("unzipped", "unzipped and open"),
            ("unbuttons", "unbuttoned and open"),
            ("unbuttoned", "unbuttoned and open"),
            ("unfastens", "unfastened"),
            ("unclasps", "unclasped"),
            ("slips off her shoulder", "slipped off the shoulder"),
            ("falls off her shoulder", "fallen off the shoulder"),
            ("loosens", "loosened"),
        ];
        for (pat, label) in DISPLACE_PATTERNS {
            if Self::contains_word_phrase(clause, pat) {
                return Some(GarmentStatus::Displaced((*label).to_string()));
            }
        }

        // Priority 4: Re-dressing / Putting Back On
        const WEAR_PATTERNS: &[&str] = &[
            "puts on", "put on", "slips back into", "buttons up", "zips up",
            "fastens", "adjusts back into place", "pulls back up",
        ];
        if WEAR_PATTERNS.iter().any(|p| Self::contains_word_phrase(clause, p)) {
            return Some(GarmentStatus::Worn);
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_slot_initialization_and_anchor_extraction() {
        let wardrobe_prose = "Angelica wears a skin-tight white bodysuit. Her arms are encased in long white gloves extending past her elbows. Her lower half is covered by a high-cut thong connected by delicate gold chains.";
        let slot = GarmentSlot::from_itemized_string(0, "Long white gloves extending past elbows", wardrobe_prose);

        assert_eq!(slot.body_zone, BodyZone::ArmsAndHands);
        assert!(slot.noun_anchors.contains(&"gloves".to_string()));
        assert!(slot.sensory_clause.is_some());
        assert!(slot.sensory_clause.unwrap().contains("encased in long white gloves"));
    }

    #[test]
    fn test_clause_scoped_mutation_scanner() {
        let mut slots = vec![
            GarmentSlot {
                slot_id: "slot_0".to_string(),
                canonical_name: "Long white gloves".to_string(),
                noun_anchors: vec!["gloves".to_string(), "white gloves".to_string()],
                body_zone: BodyZone::ArmsAndHands,
                sensory_clause: Some("Encased in long white gloves.".to_string()),
                status: GarmentStatus::Worn,
                last_mutated_turn: 0,
            },
            GarmentSlot {
                slot_id: "slot_1".to_string(),
                canonical_name: "Gold hip chains".to_string(),
                noun_anchors: vec!["chains".to_string(), "hip chains".to_string()],
                body_zone: BodyZone::HipsAndPelvis,
                sensory_clause: Some("Connected by delicate gold chains.".to_string()),
                status: GarmentStatus::Worn,
                last_mutated_turn: 0,
            },
        ];

        let action = "*She peels off her long white gloves, and then tugs aside the gold hip chains.*";
        let mutated = WardrobeMutationEngine::scan_prose_for_mutations(action, &mut slots, 1);

        assert!(mutated);
        assert_eq!(slots[0].status, GarmentStatus::Removed);
        assert!(matches!(slots[1].status, GarmentStatus::Displaced(_)));
    }

    #[test]
    fn test_piggyback_directive_parser() {
        let mut char_slots = vec![
            GarmentSlot {
                slot_id: "slot_0".to_string(),
                canonical_name: "Long white gloves".to_string(),
                noun_anchors: vec!["gloves".to_string()],
                body_zone: BodyZone::ArmsAndHands,
                sensory_clause: None,
                status: GarmentStatus::Worn,
                last_mutated_turn: 0,
            },
        ];
        let mut user_slots = Vec::new();

        let raw_thought = "I feel embarrassed doing this in front of them.\n@ATTIRE: char.gloves=removed";
        let clean = WardrobeMutationEngine::apply_piggyback_tag(raw_thought, &mut char_slots, &mut user_slots, 2);

        assert_eq!(clean, "I feel embarrassed doing this in front of them.");
        assert_eq!(char_slots[0].status, GarmentStatus::Removed);
        assert_eq!(char_slots[0].last_mutated_turn, 2);
    }

    #[test]
    fn test_word_boundary_and_false_positive_guards() {
        let mut slots = vec![
            GarmentSlot::from_itemized_string(0, "Silk top", ""),
            GarmentSlot::from_itemized_string(1, "Gold ring", ""),
            GarmentSlot::from_itemized_string(2, "Black skirt", ""),
            GarmentSlot::from_itemized_string(3, "White bra", ""),
        ];

        // "stops" contains "top", "staring" contains "ring", "embrace" contains "bra",
        // "dropped her hands" + "skirt" is NOT removing skirt, curly apostrophe negation, and question!
        let prose = "She stops and keeps staring in quiet embrace. She dropped her hands onto her skirt. She doesn\u{2019}t take off her top. Would you take off your skirt?";
        let mutated = WardrobeMutationEngine::scan_prose_for_mutations(prose, &mut slots, 3);
        assert!(!mutated, "False positives, negations, and questions must not mutate slots");
        for s in &slots {
            assert_eq!(s.status, GarmentStatus::Worn);
        }
    }

    #[test]
    fn test_piggyback_underscore_keys_all_and_user_isolation() {
        let mut char_slots = vec![
            GarmentSlot::from_itemized_string(0, "Long white gloves", ""),
            GarmentSlot::from_itemized_string(1, "Silk bodysuit", ""),
        ];
        let mut user_slots = vec![
            GarmentSlot::from_itemized_string(0, "Leather jacket", ""),
        ];

        let tag = "@ATTIRE: char.white_gloves=removed | user.jacket=displaced(unzipped)\nHello";
        let clean = WardrobeMutationEngine::apply_piggyback_tag(tag, &mut char_slots, &mut user_slots, 4);
        assert_eq!(clean, "Hello");
        assert_eq!(char_slots[0].status, GarmentStatus::Removed);
        assert_eq!(char_slots[1].status, GarmentStatus::Worn);
        assert_eq!(user_slots[0].status, GarmentStatus::Displaced("unzipped".to_string()));

        // char.all=removed marks all char slots without creating a dummy "All" slot
        WardrobeMutationEngine::apply_piggyback_tag("@ATTIRE: char.all=removed", &mut char_slots, &mut user_slots, 5);
        assert_eq!(char_slots.len(), 2);
        assert!(char_slots.iter().all(|s| s.status == GarmentStatus::Removed));
    }
}
