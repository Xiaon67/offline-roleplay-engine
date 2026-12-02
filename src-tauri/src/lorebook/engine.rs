use aho_corasick::AhoCorasickBuilder;
use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SelectiveLogic {
    AndAny,
    AndAll,
    NotAny,
    NotAll,
}

impl Default for SelectiveLogic {
    fn default() -> Self {
        Self::AndAny
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InsertionPosition {
    BeforeCharDefs,
    AfterCharDefs,
    TopOfContext,
    BottomOfContext,
    AtDepth { depth: usize },
}

impl Default for InsertionPosition {
    fn default() -> Self {
        Self::AfterCharDefs
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Lorebook {
    pub id: String,
    pub name: String,
    pub description: String,
    pub entry_count: usize,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LorebookEntry {
    pub id: String,
    pub lorebook_id: String,
    pub name: String,
    pub enabled: bool,
    pub constant: bool,
    pub keys: Vec<String>,
    pub secondary_keys: Vec<String>,
    pub selective_logic: SelectiveLogic,
    pub regex_pattern: Option<String>,
    pub case_sensitive: bool,
    pub match_whole_words: bool,
    pub exclude_recursion: bool,
    pub prevent_further_recursion: bool,
    pub scan_depth_override: Option<usize>,
    pub priority: i32,
    pub insertion_order: i32,
    pub position: InsertionPosition,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivatedLore {
    pub entry: LorebookEntry,
    pub token_cost: usize,
}

pub struct LorebookEvaluator;

impl LorebookEvaluator {
    /// Fast token estimator: 1 token ~= 3.6 ASCII chars, ~1.4 tokens per non-ASCII (CJK/emoji) char.
    pub fn estimate_tokens(text: &str) -> usize {
        if text.is_empty() {
            return 0;
        }
        let mut ascii_chars = 0usize;
        let mut non_ascii_chars = 0usize;
        for ch in text.chars() {
            if ch.is_ascii() {
                ascii_chars += 1;
            } else {
                non_ascii_chars += 1;
            }
        }
        let ascii_tokens = (ascii_chars as f64) / 3.6;
        let non_ascii_tokens = (non_ascii_chars as f64) * 1.4;
        (ascii_tokens + non_ascii_tokens).ceil() as usize
    }

    /// Evaluates which lorebook entries activate based on recent conversation turns,
    /// executing recursive scans (up to `max_recursion_steps`) and enforcing token budget.
    pub fn evaluate(
        entries: &[LorebookEntry],
        recent_messages: &[String], // Ordered newest-first (index 0 = latest turn)
        default_scan_depth: usize,
        max_recursion_steps: usize,
        token_budget: usize,
    ) -> Vec<ActivatedLore> {
        let mut activated_ids: HashSet<String> = HashSet::new();
        let mut accumulated_recursion_corpus = String::new();
        let mut frontier_recursion_corpus = String::new();
        let mut depth_haystack_cache: HashMap<usize, String> = HashMap::new();

        for step in 0..=max_recursion_steps {
            let mut newly_triggered_in_pass = Vec::new();

            for entry in entries.iter().filter(|e| e.enabled && !e.content.trim().is_empty()) {
                if activated_ids.contains(&entry.id) {
                    continue;
                }
                if step > 0 && entry.exclude_recursion {
                    continue;
                }

                if entry.constant {
                    activated_ids.insert(entry.id.clone());
                    newly_triggered_in_pass.push(entry);
                    continue;
                }

                let depth = entry.scan_depth_override.unwrap_or(default_scan_depth);
                let base_haystack = depth_haystack_cache.entry(depth).or_insert_with(|| {
                    recent_messages
                        .iter()
                        .take(depth)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join("\n")
                });

                let matched = if step == 0 {
                    Self::matches_entry(entry, base_haystack)
                } else if !entry.secondary_keys.is_empty() && !base_haystack.is_empty() {
                    // On recursive passes, allow secondary keys to cross-reference chat context
                    // while still requiring primary key activation via the recursion corpus
                    let combined = format!("{}\n{}", frontier_recursion_corpus, base_haystack);
                    Self::matches_entry_with_primary_scope(entry, &frontier_recursion_corpus, &combined)
                } else {
                    Self::matches_entry(entry, &frontier_recursion_corpus)
                };

                if matched {
                    activated_ids.insert(entry.id.clone());
                    newly_triggered_in_pass.push(entry);
                }
            }

            if newly_triggered_in_pass.is_empty() {
                break;
            }

            frontier_recursion_corpus.clear();
            for triggered in newly_triggered_in_pass {
                if !triggered.prevent_further_recursion {
                    if !frontier_recursion_corpus.is_empty() {
                        frontier_recursion_corpus.push('\n');
                    }
                    frontier_recursion_corpus.push_str(&triggered.content);
                }
            }

            if frontier_recursion_corpus.is_empty() {
                break;
            }

            if !accumulated_recursion_corpus.is_empty() {
                accumulated_recursion_corpus.push('\n');
            }
            accumulated_recursion_corpus.push_str(&frontier_recursion_corpus);
        }

        // Collect all activated entries and sort by constant DESC, priority DESC, insertion_order ASC
        let mut candidates: Vec<LorebookEntry> = entries
            .iter()
            .filter(|e| activated_ids.contains(&e.id))
            .cloned()
            .collect();

        candidates.sort_by(|a, b| {
            b.constant
                .cmp(&a.constant)
                .then_with(|| b.priority.cmp(&a.priority))
                .then_with(|| a.insertion_order.cmp(&b.insertion_order))
                .then_with(|| a.name.cmp(&b.name))
        });

        // Measure tokens and enforce budget (constant entries are always kept and count toward budget)
        let mut used_tokens = 0usize;
        let mut accepted = Vec::new();

        for entry in candidates {
            let cost = Self::estimate_tokens(&entry.content);
            if entry.constant || (used_tokens + cost <= token_budget) {
                used_tokens += cost;
                accepted.push(ActivatedLore {
                    entry,
                    token_cost: cost,
                });
            }
        }

        // Final sort by insertion_order ASC (tie-broken by priority DESC, name ASC) for deterministic placement
        accepted.sort_by(|a, b| {
            a.entry
                .insertion_order
                .cmp(&b.entry.insertion_order)
                .then_with(|| b.entry.priority.cmp(&a.entry.priority))
                .then_with(|| a.entry.name.cmp(&b.entry.name))
        });
        accepted
    }

    fn matches_entry(entry: &LorebookEntry, haystack: &str) -> bool {
        Self::matches_entry_with_primary_scope(entry, haystack, haystack)
    }

    fn matches_entry_with_primary_scope(
        entry: &LorebookEntry,
        primary_haystack: &str,
        secondary_haystack: &str,
    ) -> bool {
        if primary_haystack.is_empty() {
            return false;
        }

        // 1. Primary hit via explicit regex_pattern OR primary keys (which may include /regex/flags)
        let mut primary_hit = false;
        if let Some(pattern) = &entry.regex_pattern {
            let trimmed = pattern.trim();
            if !trimmed.is_empty() {
                if let Some(re) = Self::compile_lore_regex(trimmed, entry.case_sensitive) {
                    if re.is_match(primary_haystack) {
                        primary_hit = true;
                    }
                }
            }
        }

        if !primary_hit && !entry.keys.is_empty() {
            primary_hit = Self::any_key_matches(
                &entry.keys,
                primary_haystack,
                entry.case_sensitive,
                entry.match_whole_words,
            );
        }

        if !primary_hit {
            return false;
        }

        let valid_secondary: Vec<&str> = entry
            .secondary_keys
            .iter()
            .map(|k| k.trim())
            .filter(|k| !k.is_empty())
            .collect();

        if valid_secondary.is_empty() {
            return true;
        }

        // 2. Secondary keys selective logic
        let secondary_hits = Self::count_matching_keys(
            &valid_secondary,
            secondary_haystack,
            entry.case_sensitive,
            entry.match_whole_words,
        );

        match entry.selective_logic {
            SelectiveLogic::AndAny => secondary_hits > 0,
            SelectiveLogic::AndAll => secondary_hits == valid_secondary.len(),
            SelectiveLogic::NotAny => secondary_hits == 0,
            SelectiveLogic::NotAll => secondary_hits < valid_secondary.len(),
        }
    }

    /// Parses SillyTavern-style `/pattern/flags` or plain regex strings.
    fn compile_lore_regex(raw: &str, default_case_sensitive: bool) -> Option<Regex> {
        let trimmed = raw.trim();
        let (pattern, case_insensitive, multi_line, dot_matches_new_line) =
            if let Some(rest) = trimmed.strip_prefix('/') {
                if let Some(last_slash) = rest.rfind('/') {
                    let pat = &rest[..last_slash];
                    let flags = &rest[last_slash + 1..];
                    if !pat.is_empty() && flags.chars().all(|c| matches!(c, 'i' | 'm' | 's' | 'g' | 'u')) {
                        (
                            pat,
                            flags.contains('i') || !default_case_sensitive,
                            flags.contains('m'),
                            flags.contains('s'),
                        )
                    } else {
                        (trimmed, !default_case_sensitive, false, false)
                    }
                } else {
                    (trimmed, !default_case_sensitive, false, false)
                }
            } else {
                (trimmed, !default_case_sensitive, false, false)
            };

        RegexBuilder::new(pattern)
            .case_insensitive(case_insensitive)
            .multi_line(multi_line)
            .dot_matches_new_line(dot_matches_new_line)
            .build()
            .ok()
    }

    fn is_slash_regex(key: &str) -> bool {
        if let Some(rest) = key.strip_prefix('/') {
            if let Some(last_slash) = rest.rfind('/') {
                let pat = &rest[..last_slash];
                let flags = &rest[last_slash + 1..];
                return !pat.is_empty()
                    && flags.chars().all(|c| matches!(c, 'i' | 'm' | 's' | 'g' | 'u'));
            }
        }
        false
    }

    fn is_whole_word_match(haystack: &str, start: usize, end: usize) -> bool {
        let start_ok = haystack[..start]
            .chars()
            .next_back()
            .map(|c| !c.is_alphanumeric() && c != '_')
            .unwrap_or(true);
        let end_ok = haystack[end..]
            .chars()
            .next()
            .map(|c| !c.is_alphanumeric() && c != '_')
            .unwrap_or(true);
        start_ok && end_ok
    }

    fn any_key_matches(
        keys: &[String],
        haystack: &str,
        case_sensitive: bool,
        whole_word: bool,
    ) -> bool {
        let mut literal_keys: Vec<&str> = Vec::new();

        for raw in keys {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            if Self::is_slash_regex(trimmed) {
                if let Some(re) = Self::compile_lore_regex(trimmed, case_sensitive) {
                    if re.is_match(haystack) {
                        return true;
                    }
                }
            } else {
                literal_keys.push(trimmed);
            }
        }

        if literal_keys.is_empty() {
            return false;
        }

        let Ok(ac) = AhoCorasickBuilder::new()
            .ascii_case_insensitive(!case_sensitive)
            .build(&literal_keys)
        else {
            return false;
        };

        for mat in ac.find_iter(haystack) {
            if !whole_word || Self::is_whole_word_match(haystack, mat.start(), mat.end()) {
                return true;
            }
        }
        false
    }

    fn count_matching_keys(
        keys: &[&str],
        haystack: &str,
        case_sensitive: bool,
        whole_word: bool,
    ) -> usize {
        let mut hits = 0usize;
        let mut literal_keys: Vec<&str> = Vec::new();

        for &trimmed in keys {
            if trimmed.is_empty() {
                continue;
            }
            if Self::is_slash_regex(trimmed) {
                if let Some(re) = Self::compile_lore_regex(trimmed, case_sensitive) {
                    if re.is_match(haystack) {
                        hits += 1;
                    }
                }
            } else {
                literal_keys.push(trimmed);
            }
        }

        if literal_keys.is_empty() {
            return hits;
        }

        let Ok(ac) = AhoCorasickBuilder::new()
            .ascii_case_insensitive(!case_sensitive)
            .build(&literal_keys)
        else {
            return hits;
        };

        let mut matched_patterns: HashSet<usize> = HashSet::new();
        for mat in ac.find_iter(haystack) {
            if !whole_word || Self::is_whole_word_match(haystack, mat.start(), mat.end()) {
                matched_patterns.insert(mat.pattern().as_usize());
            }
        }
        hits + matched_patterns.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_entry(id: &str, keys: &[&str], content: &str) -> LorebookEntry {
        LorebookEntry {
            id: id.to_string(),
            lorebook_id: "book-1".to_string(),
            name: id.to_string(),
            enabled: true,
            constant: false,
            keys: keys.iter().map(|s| s.to_string()).collect(),
            secondary_keys: Vec::new(),
            selective_logic: SelectiveLogic::AndAny,
            regex_pattern: None,
            case_sensitive: false,
            match_whole_words: false,
            exclude_recursion: false,
            prevent_further_recursion: false,
            scan_depth_override: None,
            priority: 100,
            insertion_order: 100,
            position: InsertionPosition::AfterCharDefs,
            content: content.to_string(),
        }
    }

    #[test]
    fn test_constant_vs_triggered_and_disabled() {
        let mut e_const = make_entry("const", &[], "Constant world rule.");
        e_const.constant = true;

        let e_trig = make_entry("sword", &["excalibur"], "Excalibur glows with dawn light.");
        let mut e_disabled = make_entry("disabled", &["excalibur"], "Should never appear.");
        e_disabled.enabled = false;

        let msgs = vec!["She drew Excalibur from the stone.".to_string()];
        let activated = LorebookEvaluator::evaluate(&[e_const, e_trig, e_disabled], &msgs, 4, 3, 2048);

        let ids: Vec<&str> = activated.iter().map(|a| a.entry.id.as_str()).collect();
        assert!(ids.contains(&"const"));
        assert!(ids.contains(&"sword"));
        assert!(!ids.contains(&"disabled"));
    }

    #[test]
    fn test_recursive_matching_and_recursion_guards() {
        let e1 = make_entry("citadel", &["citadel"], "The Citadel houses the Sunstone Altar.");
        let mut e2 = make_entry("sunstone", &["sunstone"], "The Sunstone links directly to the Void Gate.");
        e2.prevent_further_recursion = true;
        let e3 = make_entry("voidgate", &["void gate"], "The Void Gate leads to Abyss.");

        let mut e_excluded = make_entry("altar_secret", &["sunstone altar"], "Secret excluded from recursion.");
        e_excluded.exclude_recursion = true;

        let msgs = vec!["Let us march to the Citadel.".to_string()];
        let activated = LorebookEvaluator::evaluate(
            &[e1, e2, e3, e_excluded],
            &msgs,
            4,
            3,
            2048,
        );

        let ids: Vec<&str> = activated.iter().map(|a| a.entry.id.as_str()).collect();
        assert!(ids.contains(&"citadel"));
        assert!(ids.contains(&"sunstone"));
        assert!(!ids.contains(&"voidgate"), "prevent_further_recursion must block e3");
        assert!(!ids.contains(&"altar_secret"), "exclude_recursion must block e_excluded");
    }

    #[test]
    fn test_priority_insertion_order_and_token_budget() {
        let mut e_const = make_entry("const", &[], "Constant rule.");
        e_const.constant = true;
        e_const.insertion_order = 10;

        let mut e_high = make_entry("high_prio", &["magic"], &"A".repeat(72)); // ~20 tokens
        e_high.priority = 200;
        e_high.insertion_order = 50;

        let mut e_low = make_entry("low_prio", &["magic"], &"B".repeat(72)); // ~20 tokens
        e_low.priority = 50;
        e_low.insertion_order = 20;

        let msgs = vec!["The magic hums.".to_string()];
        // Budget = 25 tokens: constant (~4) + high_prio (~20) = 24 <= 25; low_prio (~20) dropped!
        let activated = LorebookEvaluator::evaluate(&[e_low, e_high, e_const], &msgs, 4, 2, 25);

        let ids: Vec<&str> = activated.iter().map(|a| a.entry.id.as_str()).collect();
        assert_eq!(ids, vec!["const", "high_prio"]);
    }

    #[test]
    fn test_whole_word_unicode_boundary_and_selective_logic() {
        let mut e_whole = make_entry("cat", &["cat"], "Feline lore.");
        e_whole.match_whole_words = true;

        // "catch" and "écat" must NOT match whole word "cat"
        let msgs_no = vec!["Do not catch the écat.".to_string()];
        assert!(LorebookEvaluator::evaluate(&[e_whole.clone()], &msgs_no, 4, 1, 500).is_empty());

        // "“cat”" MUST match whole word "cat"
        let msgs_yes = vec!["Look at the “cat”!".to_string()];
        assert_eq!(
            LorebookEvaluator::evaluate(&[e_whole], &msgs_yes, 4, 1, 500).len(),
            1
        );

        // SelectiveLogic::AndAll and NotAny
        let mut e_and_all = make_entry("ritual", &["ritual"], "Full ritual.");
        e_and_all.secondary_keys = vec!["moon".to_string(), "blood".to_string()];
        e_and_all.selective_logic = SelectiveLogic::AndAll;

        assert!(LorebookEvaluator::evaluate(&[e_and_all.clone()], &["ritual under the moon".to_string()], 4, 1, 500).is_empty());
        assert_eq!(
            LorebookEvaluator::evaluate(&[e_and_all], &["blood ritual under the moon".to_string()], 4, 1, 500).len(),
            1
        );
    }

    #[test]
    fn test_regex_keys_and_scan_depth_override() {
        let mut e_regex = make_entry("drake", &[r"/\b(dragon|wyrm)s?\b/i"], "Dragon lore.");
        e_regex.secondary_keys = vec!["forbidden".to_string()];
        e_regex.selective_logic = SelectiveLogic::NotAny;

        assert_eq!(
            LorebookEvaluator::evaluate(&[e_regex.clone()], &["Two Wyrms flew overhead.".to_string()], 4, 1, 500).len(),
            1
        );
        assert!(
            LorebookEvaluator::evaluate(&[e_regex], &["The forbidden wyrm.".to_string()], 4, 1, 500).is_empty()
        );

        let mut e_depth = make_entry("old", &["lantern"], "Old lantern.");
        e_depth.scan_depth_override = Some(1);
        let msgs = vec!["Latest message".to_string(), "Older message with lantern".to_string()];
        assert!(LorebookEvaluator::evaluate(&[e_depth.clone()], &msgs, 4, 1, 500).is_empty());
        e_depth.scan_depth_override = Some(2);
        assert_eq!(LorebookEvaluator::evaluate(&[e_depth], &msgs, 4, 1, 500).len(), 1);
    }
}
