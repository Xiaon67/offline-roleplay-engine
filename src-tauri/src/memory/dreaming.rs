use crate::memory::decay::{cosine_similarity, embed_text_passage};
use crate::memory::types::{
    CoreMemoryState, EpisodicMemoryRecord, ExtractedMemoryOp, ExtractedStatePatch, MemoryCategory,
};
use uuid::Uuid;

#[derive(Debug, Default)]
pub struct ConsolidationResult {
    pub updated_records: Vec<EpisodicMemoryRecord>,
    pub archived_count: usize,
    pub pruned_count: usize,
    pub cluster_merged_count: usize,
    pub superseded_count: usize,
}

fn normalized_predicate_group(tag: &str) -> Option<String> {
    let t = tag.trim().to_ascii_lowercase();
    if t.is_empty() || t.starts_with("dialogue:turn_") {
        return None;
    }
    if t == "spatial:cabin_table_seated" || t == "spatial:posture" || t == "spatial:standing" {
        return Some("spatial:posture".to_string());
    }
    Some(t)
}

/// Executes an offline dreaming consolidation cycle:
/// 1. Prunes transient memories whose effective score falls below threshold or went unrecalled
/// 2. Merges semantically redundant episodic memories (cosine similarity >= 0.88)
/// 3. Advances supersession chains for contradicting/updated records on the same semantic predicate
pub fn execute_dreaming_consolidation(
    mut records: Vec<EpisodicMemoryRecord>,
) -> ConsolidationResult {
    let mut result = ConsolidationResult::default();
    let current_turn = records
        .iter()
        .map(|r| r.created_at_turn.max(r.last_recalled_turn))
        .max()
        .unwrap_or(0);

    // Step 1: Prune transient memories older than 15 turns with zero recalls, or heavily decayed low-recall transients
    for r in &mut records {
        if r.category == MemoryCategory::Transient && !r.is_archived {
            let age = current_turn.saturating_sub(r.last_recalled_turn.max(r.created_at_turn));
            if (age > 15 && r.recall_count == 0) || (age > 45 && r.recall_count <= 1) {
                r.is_archived = true;
                result.archived_count += 1;
                result.pruned_count += 1;
            }
        }
    }

    // Step 2: Semantic clustering and redundancy deduplication
    let len = records.len();
    for i in 0..len {
        if records[i].is_archived {
            continue;
        }
        for j in (i + 1)..len {
            if records[j].is_archived {
                continue;
            }
            if records[i].category != records[j].category
                || records[i].embedding.is_empty()
                || records[j].embedding.is_empty()
            {
                continue;
            }

            let tag_i = normalized_predicate_group(&records[i].subject_predicate_tag);
            let tag_j = normalized_predicate_group(&records[j].subject_predicate_tag);
            let same_semantic_tag = tag_i.is_some() && tag_i == tag_j;
            let both_untagged_or_dialogue = tag_i.is_none() && tag_j.is_none();

            if !same_semantic_tag && !both_untagged_or_dialogue {
                continue;
            }

            let sim = cosine_similarity(&records[i].embedding, &records[j].embedding);
            let threshold = if same_semantic_tag { 0.88 } else { 0.92 };
            if sim >= threshold {
                // Retain the one with higher recall_count, then later created_at_turn, then longer summary
                let j_wins = (
                    records[j].recall_count,
                    records[j].created_at_turn,
                    records[j].summary_text.len(),
                ) > (
                    records[i].recall_count,
                    records[i].created_at_turn,
                    records[i].summary_text.len(),
                );

                let (winner, loser) = if j_wins { (j, i) } else { (i, j) };
                let loser_id = records[loser].id;
                let winner_id = records[winner].id;
                let loser_recalls = records[loser].recall_count;
                let loser_last_recalled = records[loser].last_recalled_turn;
                let loser_arousal = records[loser].emotional_arousal;

                records[winner].recall_count = records[winner].recall_count.saturating_add(loser_recalls);
                records[winner].last_recalled_turn = records[winner].last_recalled_turn.max(loser_last_recalled);
                if loser_arousal.is_finite() {
                    records[winner].emotional_arousal = records[winner].emotional_arousal.max(loser_arousal);
                }
                records[loser].is_archived = true;
                records[loser].superseded_by = Some(winner_id);
                let _ = loser_id;
                result.cluster_merged_count += 1;
                result.archived_count += 1;

                if winner == j {
                    break;
                }
            }
        }
    }

    // Step 3: Advance supersession chains for contradicting/updated records sharing a semantic predicate
    let mut latest_by_predicate: std::collections::HashMap<String, (u32, i64, Uuid)> =
        std::collections::HashMap::new();
    for r in &records {
        if r.is_archived {
            continue;
        }
        if let Some(group) = normalized_predicate_group(&r.subject_predicate_tag) {
            let candidate = (r.created_at_turn, r.created_at, r.id);
            match latest_by_predicate.get(&group) {
                Some(existing) if *existing >= candidate => {}
                _ => {
                    latest_by_predicate.insert(group, candidate);
                }
            }
        }
    }

    for r in &mut records {
        if r.is_archived {
            continue;
        }
        if let Some(group) = normalized_predicate_group(&r.subject_predicate_tag) {
            if let Some(&(_, _, newest_id)) = latest_by_predicate.get(&group) {
                if r.id != newest_id && r.supersession_factor > 0.16 {
                    r.supersession_factor = 0.15;
                    r.superseded_by = Some(newest_id);
                    result.superseded_count += 1;
                }
            }
        }
    }

    result.updated_records = records;
    result
}

/// Strips `<thought>...</thought>` blocks and cleans markdown asterisks/quotes
pub fn strip_thought_and_markdown(raw: &str) -> String {
    let mut text = raw.to_string();
    while let Some(start) = text.find("<thought>") {
        if let Some(end) = text[start..].find("</thought>") {
            text.replace_range(start..start + end + 10, " ");
        } else {
            text.truncate(start);
            break;
        }
    }
    text.replace('*', " ")
        .replace('"', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Automatically extracts a high-density episodic memory record from a dialogue turn.
/// Does NOT require the LLM to output [MEMORY_OP] tags. Synthesizes spatial, action,
/// emotional, and milestone events into compact episodic summaries.
pub fn extract_episodic_memory_from_turn(
    session_id: Uuid,
    turn_index: u32,
    user_name: &str,
    char_name: &str,
    user_input: &str,
    assistant_reply: &str,
) -> Option<EpisodicMemoryRecord> {
    let clean_user = strip_thought_and_markdown(user_input);
    let clean_asst = strip_thought_and_markdown(assistant_reply);

    if clean_asst.is_empty() {
        return None;
    }

    let user_lower = clean_user.to_lowercase();
    let asst_lower = clean_asst.to_lowercase();

    // 1. Spatial / Posture / Location Transition (Milestone / High Retention)
    let is_sitting = asst_lower.contains("sat down")
        || asst_lower.contains("sitting down")
        || asst_lower.contains("seated herself")
        || asst_lower.contains("sits down")
        || asst_lower.contains("pulls out a")
        || asst_lower.contains("pulled out a")
        || asst_lower.contains("sits across")
        || asst_lower.contains("sitting across")
        || asst_lower.contains("seated across")
        || asst_lower.contains("lowered herself into")
        || asst_lower.contains("slumped into")
        || asst_lower.contains("settled into the chair")
        || asst_lower.contains("settled at the table")
        || asst_lower.contains("takes a seat")
        || asst_lower.contains("took a seat")
        || asst_lower.contains("taking a seat")
        || asst_lower.contains("joins you at the table");

    let is_entering = asst_lower.contains("stepped inside")
        || asst_lower.contains("entered the cabin")
        || asst_lower.contains("stepped through the door")
        || asst_lower.contains("crossed the threshold")
        || asst_lower.contains("walked into the");

    let is_standing = (asst_lower.contains("stood up")
        || asst_lower.contains("rose to her feet")
        || asst_lower.contains("remained standing")
        || asst_lower.contains("backed toward the door"))
        && !is_sitting;

    if is_sitting {
        let summary = format!(
            "{} entered the cabin and sat down opposite {} at the wooden table.",
            char_name, user_name
        );
        let embedding = embed_text_passage(&summary);
        return Some(EpisodicMemoryRecord {
            id: Uuid::new_v4(),
            session_id,
            category: MemoryCategory::Milestone,
            summary_text: summary,
            subject_predicate_tag: "spatial:cabin_table_seated".to_string(),
            embedding,
            created_at_turn: turn_index,
            last_recalled_turn: turn_index,
            recall_count: 1,
            emotional_arousal: 0.85,
            supersession_factor: 1.0,
            superseded_by: None,
            is_archived: false,
            created_at: chrono::Utc::now().timestamp(),
        });
    }

    if is_entering && !is_standing {
        let summary = format!(
            "{} entered the cabin, stepping past the doorway threshold.",
            char_name
        );
        let embedding = embed_text_passage(&summary);
        return Some(EpisodicMemoryRecord {
            id: Uuid::new_v4(),
            session_id,
            category: MemoryCategory::Episodic,
            summary_text: summary,
            subject_predicate_tag: "spatial:entered_cabin".to_string(),
            embedding,
            created_at_turn: turn_index,
            last_recalled_turn: turn_index,
            recall_count: 1,
            emotional_arousal: 0.6,
            supersession_factor: 1.0,
            superseded_by: None,
            is_archived: false,
            created_at: chrono::Utc::now().timestamp(),
        });
    }

    // 2. Gift / Item Handover
    let is_gift = user_lower.contains("give")
        || user_lower.contains("hands you")
        || user_lower.contains("gift")
        || asst_lower.contains("accepted the")
        || asst_lower.contains("held the pebble")
        || asst_lower.contains("took the charm");

    if is_gift {
        let summary = format!(
            "{} and {} exchanged a keepsake gift/charm in the cabin.",
            user_name, char_name
        );
        let embedding = embed_text_passage(&summary);
        return Some(EpisodicMemoryRecord {
            id: Uuid::new_v4(),
            session_id,
            category: MemoryCategory::Milestone,
            summary_text: summary,
            subject_predicate_tag: "item:keepsake_gift".to_string(),
            embedding,
            created_at_turn: turn_index,
            last_recalled_turn: turn_index,
            recall_count: 1,
            emotional_arousal: 0.8,
            supersession_factor: 1.0,
            superseded_by: None,
            is_archived: false,
            created_at: chrono::Utc::now().timestamp(),
        });
    }

    // 3. Oath / Agreement / Pact
    let is_pact = user_lower.contains("promise")
        || user_lower.contains("agree")
        || user_lower.contains("together")
        || asst_lower.contains("nodded in agreement")
        || asst_lower.contains("promised")
        || asst_lower.contains("agreed to join");

    if is_pact {
        let summary = format!(
            "{} and {} established a mutual pact and agreed to work together.",
            user_name, char_name
        );
        let embedding = embed_text_passage(&summary);
        return Some(EpisodicMemoryRecord {
            id: Uuid::new_v4(),
            session_id,
            category: MemoryCategory::Milestone,
            summary_text: summary,
            subject_predicate_tag: "relational:pact_agreement".to_string(),
            embedding,
            created_at_turn: turn_index,
            last_recalled_turn: turn_index,
            recall_count: 1,
            emotional_arousal: 0.9,
            supersession_factor: 1.0,
            superseded_by: None,
            is_archived: false,
            created_at: chrono::Utc::now().timestamp(),
        });
    }

    // 4. Default Episodic Narrative Compaction (captures the dialogue exchange)
    let user_snip: String = clean_user.chars().take(80).collect();
    let asst_snip: String = clean_asst.chars().take(120).collect();
    let summary = if user_snip.trim().is_empty() {
        format!("Turn {}: {} said: \"{}\"", turn_index, char_name, asst_snip.trim())
    } else {
        format!(
            "Turn {}: {} said: \"{}\". {} responded: \"{}\"",
            turn_index, user_name, user_snip.trim(), char_name, asst_snip.trim()
        )
    };
    let embedding = embed_text_passage(&summary);

    Some(EpisodicMemoryRecord {
        id: Uuid::new_v4(),
        session_id,
        category: MemoryCategory::Episodic,
        summary_text: summary,
        subject_predicate_tag: format!("dialogue:turn_{}", turn_index),
        embedding,
        created_at_turn: turn_index,
        last_recalled_turn: turn_index,
        recall_count: 0,
        emotional_arousal: 0.35,
        supersession_factor: 0.9,
        superseded_by: None,
        is_archived: false,
        created_at: chrono::Utc::now().timestamp_millis(),
    })
}

/// Automatically extracts and persists an episodic memory record to the database for this turn
pub fn record_turn_episodic_memory(
    conn: &rusqlite::Connection,
    session_id: Uuid,
    turn_index: u32,
    user_name: &str,
    char_name: &str,
    user_input: &str,
    assistant_reply: &str,
) -> Option<EpisodicMemoryRecord> {
    if let Some(record) = extract_episodic_memory_from_turn(
        session_id,
        turn_index,
        user_name,
        char_name,
        user_input,
        assistant_reply,
    ) {
        if let Err(e) = crate::storage::db::Database::upsert_episodic_memory(conn, &record) {
            log::warn!("[dreaming] Failed to persist episodic memory: {:?}", e);
        }
        Some(record)
    } else {
        None
    }
}

/// Backfills missing episodic memories for any historical turns in a session that don't have one
pub fn backfill_session_episodic_memories(
    conn: &rusqlite::Connection,
    session_id: Uuid,
    user_name: &str,
    char_name: &str,
) -> usize {
    let mut stmt = match conn.prepare(
        "SELECT u.turn_index, u.dialogue_text, a.dialogue_text
         FROM messages u
         JOIN messages a ON u.session_id = a.session_id AND u.turn_index = a.turn_index AND a.role = 'assistant'
         WHERE u.session_id = ?1 AND u.role = 'user'
         ORDER BY u.turn_index ASC;",
    ) {
        Ok(s) => s,
        Err(_) => return 0,
    };

    let rows: Vec<(u32, String, String)> = stmt
        .query_map(rusqlite::params![session_id.to_string()], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })
        .map(|iter| iter.filter_map(|r| r.ok()).collect())
        .unwrap_or_default();

    let mut backfilled = 0usize;
    for (turn, user_msg, bot_msg) in rows {
        // Check if an episodic memory already exists for this turn
        let exists: bool = conn
            .query_row(
                "SELECT 1 FROM episodic_memories WHERE session_id = ?1 AND created_at_turn = ?2 LIMIT 1;",
                rusqlite::params![session_id.to_string(), turn],
                |_| Ok(true),
            )
            .unwrap_or(false);

        if !exists {
            if let Some(record) = extract_episodic_memory_from_turn(
                session_id,
                turn,
                user_name,
                char_name,
                &user_msg,
                &bot_msg,
            ) {
                let _ = crate::storage::db::Database::upsert_episodic_memory(conn, &record);
                backfilled += 1;
            }
        }
    }
    backfilled
}

fn normalize_smart_punctuation(s: &str) -> String {
    s.replace(['\u{2019}', '\u{2018}'], "'")
        .replace(['\u{201C}', '\u{201D}'], "\"")
}

fn sentence_has_negation_or_question(sentence: &str) -> bool {
    let trimmed = sentence.trim();
    if trimmed.ends_with('?') {
        return true;
    }
    let lower = normalize_smart_punctuation(trimmed).to_lowercase();
    if lower.contains('?')
        && (lower.contains("are you")
            || lower.contains("why are you")
            || lower.contains("do you")
            || lower.contains("did you")
            || lower.contains("were you")
            || lower.contains("can you")
            || lower.contains("will you")
            || lower.contains("would you")
            || lower.contains("where"))
    {
        return true;
    }
    const NEG_OR_HYPO: &[&str] = &[
        "not ",
        "n't ",
        "never ",
        "without ",
        "refused to ",
        "refuses to ",
        "instead of ",
        "almost ",
        "nearly ",
        "hesitated to ",
        "hesitates to ",
    ];
    NEG_OR_HYPO.iter().any(|n| lower.contains(n))
}

fn split_narrative_sentences(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0usize;
    for (idx, ch) in text.char_indices() {
        if matches!(ch, '.' | '!' | '?' | '\n') {
            let end = idx + ch.len_utf8();
            let seg = text[start..end].trim();
            if !seg.is_empty() {
                out.push(seg);
            }
            start = end;
        }
    }
    if start < text.len() {
        let tail = text[start..].trim();
        if !tail.is_empty() {
            out.push(tail);
        }
    }
    out
}

/// Parses all `[MEMORY_OP: ...]` operations from assistant's thinking block.
pub fn parse_all_memory_ops(thought_text: &str) -> Vec<ExtractedMemoryOp> {
    static MEM_OP_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = MEM_OP_RE.get_or_init(|| {
        regex::Regex::new(r"(?i)\[\s*MEMORY_OP\s*:\s*([^\]]+)\]").unwrap()
    });

    let mut ops = Vec::new();
    let mut saw_explicit_none = false;

    for caps in re.captures_iter(thought_text) {
        let op_str = caps.get(1).map(|m| m.as_str().trim()).unwrap_or("");
        let upper = op_str.to_ascii_uppercase();
        if upper == "NONE" || upper == "NOOP" || upper == "SKIP" {
            saw_explicit_none = true;
            continue;
        }
        if let Some(rest) = op_str.split_once(':') {
            let kind = rest.0.trim().to_ascii_uppercase();
            let payload = rest.1.trim();
            if payload.is_empty() {
                continue;
            }
            match kind.as_str() {
                "MILESTONE" | "PROMISE" | "SECRET" => {
                    ops.push(ExtractedMemoryOp::SaveMilestone(payload.to_string()));
                }
                "FACT" | "EPISODIC" => {
                    ops.push(ExtractedMemoryOp::SaveEpisodic(payload.to_string()));
                }
                _ => {}
            }
        }
    }

    if ops.is_empty() && !saw_explicit_none {
        if let Some(pos) = detect_narrative_posture_change(thought_text) {
            ops.push(ExtractedMemoryOp::SaveMilestone(format!(
                "Character posture transitioned to {}",
                pos
            )));
        }
    }

    ops
}

/// Parses memory operation from assistant's thinking block.
/// If no explicit [MEMORY_OP] tag is present, falls back to parsing narrative changes.
pub fn parse_memory_op(thought_text: &str) -> ExtractedMemoryOp {
    let ops = parse_all_memory_ops(thought_text);
    if let Some(milestone) = ops.iter().find(|op| matches!(op, ExtractedMemoryOp::SaveMilestone(_))) {
        return milestone.clone();
    }
    ops.into_iter().next().unwrap_or(ExtractedMemoryOp::None)
}

fn parse_state_patch_kv_pairs(body: &str, patch: &mut ExtractedStatePatch) {
    static KV_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = KV_RE.get_or_init(|| {
        regex::Regex::new(
            r#"(?i)\b(mood|emotion|trust_delta|trust|scene|location|character_posture|posture|user_posture|character_attire|attire|clothing|user_attire)\s*[:=]\s*(?:"((?:[^"\\]|\\.)*)"|'((?:[^'\\]|\\.)*)'|([^,\]\n\r]+))"#,
        )
        .unwrap()
    });

    for caps in re.captures_iter(body) {
        let key = caps.get(1).map(|m| m.as_str().to_ascii_lowercase()).unwrap_or_default();
        let raw_val = caps
            .get(2)
            .or_else(|| caps.get(3))
            .or_else(|| caps.get(4))
            .map(|m| m.as_str().trim().replace("\\\"", "\"").replace("\\'", "'"))
            .unwrap_or_default();
        let val = raw_val.trim();
        if val.is_empty() {
            continue;
        }

        match key.as_str() {
            "mood" | "emotion" => {
                if patch.mood.is_none() {
                    patch.mood = Some(val.to_string());
                }
            }
            "trust_delta" | "trust" => {
                if patch.trust_delta.is_none() {
                    if let Ok(delta) = val.parse::<f32>() {
                        if delta.is_finite() {
                            patch.trust_delta = Some(delta);
                        }
                    }
                }
            }
            "scene" | "location" => {
                if patch.scene.is_none() {
                    patch.scene = Some(val.to_string());
                }
            }
            "character_posture" | "posture" => {
                if patch.character_posture.is_none() {
                    patch.character_posture = Some(val.to_string());
                }
            }
            "user_posture" => {
                if patch.user_posture.is_none() {
                    patch.user_posture = Some(val.to_string());
                }
            }
            "character_attire" | "attire" | "clothing" => {
                if patch.character_attire.is_none() {
                    patch.character_attire = Some(val.to_string());
                }
            }
            "user_attire" => {
                if patch.user_attire.is_none() {
                    patch.user_attire = Some(val.to_string());
                }
            }
            _ => {}
        }
    }
}

/// Scans raw generated dialogue or thoughts for explicit `STATE_PATCH:` blocks and narrative cues.
pub fn parse_state_patch(text: &str) -> ExtractedStatePatch {
    static PATCH_BLOCK_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    static INLINE_TAG_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();

    let normalized = normalize_smart_punctuation(text);
    let mut patch = ExtractedStatePatch::default();

    let block_re = PATCH_BLOCK_RE.get_or_init(|| {
        regex::Regex::new(r"(?i)STATE_PATCH\s*:\s*(?:\[([^\]]*)\]|([^\n\r]+))").unwrap()
    });
    for caps in block_re.captures_iter(&normalized) {
        if let Some(body) = caps.get(1).or_else(|| caps.get(2)) {
            parse_state_patch_kv_pairs(body.as_str(), &mut patch);
        }
    }

    // Also parse standalone bracketed state tags like [mood="Guarded"] or [trust_delta=+5]
    let inline_re = INLINE_TAG_RE.get_or_init(|| {
        regex::Regex::new(
            r#"(?i)\[\s*((?:mood|trust_delta|scene|character_posture|user_posture|attire|clothing)\s*=\s*[^\]]+)\]"#,
        )
        .unwrap()
    });
    for caps in inline_re.captures_iter(&normalized) {
        if let Some(body) = caps.get(1) {
            parse_state_patch_kv_pairs(body.as_str(), &mut patch);
        }
    }

    // Fall back to deterministic narrative detectors for any unpopulated fields
    if patch.scene.is_none() {
        patch.scene = detect_narrative_scene_change(&normalized);
    }
    if patch.character_posture.is_none() {
        patch.character_posture = detect_narrative_posture_change(&normalized);
    }
    if patch.character_attire.is_none() {
        patch.character_attire = detect_narrative_clothing_change(&normalized);
    }

    patch
}

pub fn detect_narrative_clothing_change(text: &str) -> Option<String> {
    let normalized = normalize_smart_punctuation(text);
    for sentence in split_narrative_sentences(&normalized) {
        if sentence_has_negation_or_question(sentence) {
            continue;
        }
        let lower = sentence.to_lowercase();
        if lower.contains("took off her cloak") || lower.contains("removed her cloak") {
            return Some("travel-worn tunic without cloak".to_string());
        } else if lower.contains("donned her cloak") || lower.contains("put on her cloak") {
            return Some("heavy hooded travelling cloak".to_string());
        }
    }
    None
}

/// Detects character posture changes from assistant narrative text.
/// Excludes questions/interrogatives (e.g. "Are you sitting down?") and negated clauses
/// so questions or refusals never accidentally trigger a false posture change.
pub fn detect_narrative_posture_change(text: &str) -> Option<String> {
    let normalized = normalize_smart_punctuation(text);
    for sentence in split_narrative_sentences(&normalized) {
        if sentence_has_negation_or_question(sentence) {
            continue;
        }
        let lower = sentence.to_lowercase();
        if lower.contains("sat down")
            || lower.contains("sitting down")
            || lower.contains("seated herself")
            || lower.contains("sits down")
            || lower.contains("pulls out a")
            || lower.contains("pulled out a")
            || lower.contains("sits across")
            || lower.contains("sitting across")
            || lower.contains("seated across")
            || lower.contains("lowered herself into")
            || lower.contains("slumped into")
            || lower.contains("settled into the chair")
            || lower.contains("settled at the table")
            || lower.contains("takes a seat")
            || lower.contains("took a seat")
            || lower.contains("taking a seat")
            || lower.contains("joins you at the table")
        {
            return Some("sitting down at the wooden table opposite the user".to_string());
        } else if lower.contains("stood up")
            || lower.contains("rose from")
            || lower.contains("rose to her feet")
            || lower.contains("stood to her feet")
        {
            return Some("standing upright".to_string());
        } else if lower.contains("leaning against the wall") {
            return Some("leaning against the timber wall".to_string());
        }
    }
    None
}

pub fn detect_narrative_scene_change(text: &str) -> Option<String> {
    let normalized = normalize_smart_punctuation(text);
    for sentence in split_narrative_sentences(&normalized) {
        if sentence_has_negation_or_question(sentence) {
            continue;
        }
        let lower = sentence.to_lowercase();
        if lower.contains("stepped inside")
            || lower.contains("entered the cabin")
            || lower.contains("stepped through the door")
            || lower.contains("crossed the threshold")
            || lower.contains("stepped across the threshold")
            || lower.contains("entered the")
            || lower.contains("stepped into")
            || lower.contains("walked into")
        {
            return Some("inside the warm secluded cabin near the hearth and wooden table".to_string());
        } else if lower.contains("stepped outside")
            || lower.contains("into the woods")
            || lower.contains("into the forest")
        {
            return Some("outside in the dark whispering woods".to_string());
        }
    }
    None
}

pub fn derive_intimacy_stage(trust_score: f32) -> &'static str {
    if trust_score < -40.0 {
        "Hostile"
    } else if trust_score < -10.0 {
        "Wary"
    } else if trust_score < 25.0 {
        "Acquaintance"
    } else if trust_score < 60.0 {
        "Friendly"
    } else if trust_score < 85.0 {
        "Confidant"
    } else {
        "Bonded"
    }
}

pub fn apply_state_patch(core: &mut CoreMemoryState, patch: ExtractedStatePatch) {
    if let Some(mood) = patch.mood {
        let clean = mood.trim();
        if !clean.is_empty() {
            core.current_mood = clean.to_string();
        }
    }
    if let Some(delta) = patch.trust_delta {
        if delta.is_finite() {
            let clamped_delta = delta.clamp(-25.0, 25.0);
            let base = if core.trust_score.is_finite() {
                core.trust_score
            } else {
                0.0
            };
            core.trust_score = (base + clamped_delta).clamp(-100.0, 100.0);
            core.intimacy_stage = derive_intimacy_stage(core.trust_score).to_string();
        }
    }
    if let Some(pos) = patch.character_posture {
        let clean = pos.trim();
        if !clean.is_empty() {
            core.character_posture = clean.to_string();
        }
    }
    if let Some(upos) = patch.user_posture {
        let clean = upos.trim();
        if !clean.is_empty() {
            core.user_posture = clean.to_string();
        }
    }
    if let Some(loc) = patch.scene {
        let clean = loc.trim();
        if !clean.is_empty() {
            core.current_scene_location = clean.to_string();
        }
    }
    if let Some(cloth) = patch.character_attire {
        let clean = cloth.trim();
        if !clean.is_empty() {
            core.character_attire = clean.to_string();
        }
    }
    if let Some(ucloth) = patch.user_attire {
        let clean = ucloth.trim();
        if !clean.is_empty() {
            core.user_attire = clean.to_string();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_episodic_memory_sitting_milestone() {
        let sid = Uuid::new_v4();
        let user_msg = "Please come in and sit down at the table across from me.";
        let asst_msg = "*Aria steps through the door and pulls out a wooden chair, sitting down across from you at the table.* Thank you.";

        let mem = extract_episodic_memory_from_turn(sid, 1, "Kael", "Aria", user_msg, asst_msg).expect("Should extract");
        assert_eq!(mem.category, MemoryCategory::Milestone);
        assert_eq!(mem.subject_predicate_tag, "spatial:cabin_table_seated");
        assert!(mem.summary_text.contains("sat down opposite Kael at the wooden table"));
        assert_eq!(mem.embedding.len(), 384);
        assert!(mem.embedding.iter().any(|&x| x.abs() > 1e-6));
    }

    #[test]
    fn test_question_does_not_mutate_posture() {
        let q = "Are you sitting down right now or are you standing?";
        let patch = detect_narrative_posture_change(q);
        assert!(patch.is_none(), "Questions must not mutate posture state");

        let neg = "She didn't sit down at the table; she remained wary.";
        assert!(detect_narrative_posture_change(neg).is_none());

        let mixed = "Are you sitting down? *Aria stood up and walked over.*";
        assert_eq!(
            detect_narrative_posture_change(mixed),
            Some("standing upright".to_string())
        );
    }

    #[test]
    fn test_parse_memory_op_fallback() {
        let thought = "I need to rest my legs, so I will take a seat. *she sat down at the table*";
        let op = parse_memory_op(thought);
        match op {
            ExtractedMemoryOp::SaveMilestone(p) => {
                assert!(p.contains("sitting down at the wooden table"));
            }
            _ => panic!("Expected SaveMilestone fallback"),
        }
    }

    #[test]
    fn test_parse_memory_op_explicit_tags_and_none() {
        let none_thought = "Just idle chatter. [MEMORY_OP: NONE] *she sat down*";
        assert_eq!(parse_memory_op(none_thought), ExtractedMemoryOp::None);

        let multi = "[memory_op: fact: User dislikes bitter tea]\n[MEMORY_OP: MILESTONE: Swore an oath under the oak]";
        let all = parse_all_memory_ops(multi);
        assert_eq!(all.len(), 2);
        assert_eq!(
            parse_memory_op(multi),
            ExtractedMemoryOp::SaveMilestone("Swore an oath under the oak".to_string())
        );
    }

    #[test]
    fn test_parse_and_apply_state_patch_full() {
        let thought = r#"Let's update state.
STATE_PATCH: [scene="Moonlit Courtyard", mood="Warm & Attentive", trust_delta=+12.5, character_posture="sitting on the stone bench", user_posture="leaning on the balustrade"]"#;
        let patch = parse_state_patch(thought);
        assert_eq!(patch.scene.as_deref(), Some("Moonlit Courtyard"));
        assert_eq!(patch.mood.as_deref(), Some("Warm & Attentive"));
        assert_eq!(patch.trust_delta, Some(12.5));
        assert_eq!(patch.character_posture.as_deref(), Some("sitting on the stone bench"));
        assert_eq!(patch.user_posture.as_deref(), Some("leaning on the balustrade"));

        let mut core = CoreMemoryState::default();
        core.trust_score = 50.0;
        apply_state_patch(&mut core, patch);
        assert_eq!(core.current_scene_location, "Moonlit Courtyard");
        assert_eq!(core.current_mood, "Warm & Attentive");
        assert!((core.trust_score - 62.5).abs() < 1e-5);
        assert_eq!(core.intimacy_stage, "Confidant");

        // Clamping & NaN safety
        apply_state_patch(
            &mut core,
            ExtractedStatePatch {
                trust_delta: Some(f32::NAN),
                ..Default::default()
            },
        );
        assert!((core.trust_score - 62.5).abs() < 1e-5);

        core.trust_score = 95.0;
        apply_state_patch(
            &mut core,
            ExtractedStatePatch {
                trust_delta: Some(20.0),
                ..Default::default()
            },
        );
        assert_eq!(core.trust_score, 100.0);
        assert_eq!(core.intimacy_stage, "Bonded");
    }

    #[test]
    fn test_dreaming_consolidation_pruning_dedup_and_supersession() {
        let sid = Uuid::new_v4();
        let make_rec = |turn: u32, cat: MemoryCategory, tag: &str, text: &str, recalls: u32| {
            EpisodicMemoryRecord {
                id: Uuid::new_v4(),
                session_id: sid,
                category: cat,
                summary_text: text.to_string(),
                subject_predicate_tag: tag.to_string(),
                embedding: embed_text_passage(text),
                created_at_turn: turn,
                last_recalled_turn: turn,
                recall_count: recalls,
                emotional_arousal: 0.5,
                supersession_factor: 1.0,
                superseded_by: None,
                is_archived: false,
                created_at: turn as i64 * 1000,
            }
        };

        let stale_transient = make_rec(1, MemoryCategory::Transient, "mood:idle", "She glanced out the window briefly.", 0);
        let dup_a = make_rec(5, MemoryCategory::Episodic, "dialogue:turn_5", "Aria handed over the silver lantern by the hearth.", 1);
        let dup_b = make_rec(8, MemoryCategory::Episodic, "dialogue:turn_8", "Aria handed over the silver lantern by the hearth.", 3);
        let old_posture = make_rec(10, MemoryCategory::Milestone, "spatial:cabin_table_seated", "Aria entered the cabin and sat down opposite User at the wooden table.", 2);
        let new_posture = make_rec(25, MemoryCategory::Milestone, "spatial:standing", "Aria stood up from the wooden chair and walked toward the bookshelf.", 1);

        let result = execute_dreaming_consolidation(vec![
            stale_transient.clone(),
            dup_a.clone(),
            dup_b.clone(),
            old_posture.clone(),
            new_posture.clone(),
        ]);

        assert_eq!(result.pruned_count, 1);
        assert_eq!(result.cluster_merged_count, 1);
        assert_eq!(result.superseded_count, 1);

        let stale_out = result.updated_records.iter().find(|r| r.id == stale_transient.id).unwrap();
        assert!(stale_out.is_archived);

        let dup_a_out = result.updated_records.iter().find(|r| r.id == dup_a.id).unwrap();
        let dup_b_out = result.updated_records.iter().find(|r| r.id == dup_b.id).unwrap();
        assert!(dup_a_out.is_archived);
        assert_eq!(dup_a_out.superseded_by, Some(dup_b.id));
        assert_eq!(dup_b_out.recall_count, 4);

        let old_pos_out = result.updated_records.iter().find(|r| r.id == old_posture.id).unwrap();
        let new_pos_out = result.updated_records.iter().find(|r| r.id == new_posture.id).unwrap();
        assert!(!old_pos_out.is_archived);
        assert!((old_pos_out.supersession_factor - 0.15).abs() < 1e-5);
        assert_eq!(old_pos_out.superseded_by, Some(new_posture.id));
        assert_eq!(new_pos_out.supersession_factor, 1.0);
    }
}
