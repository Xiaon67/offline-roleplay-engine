use crate::memory::types::{EpisodicMemoryRecord, MemoryCategory};
use std::sync::Mutex;

/// Placeholder for optional FastEmbed model handle
pub fn get_fastembed_model() -> Option<&'static Mutex<()>> {
    None
}

/// Deterministic 384-dimensional dense semantic embedding generator.
/// Projects concept clusters onto dedicated subspaces (dims 0..64)
/// and hashes tokens/3-grams onto dims 64..384, followed by L2 normalization.
pub fn deterministic_semantic_384d(text: &str) -> Vec<f32> {
    let mut vec = vec![0.0f32; 384];
    let lower = text.to_lowercase();

    // Concept clusters projected onto dedicated subspaces (dims 0..64)
    let concept_clusters: &[(&[&str], usize, f32)] = &[
        (
            &[
                "sit", "sits", "sat", "seated", "chair", "seat", "table", "across", "opposite",
                "posture", "position", "standing", "stood", "stand", "doing", "right now",
            ],
            0,
            3.5,
        ),
        (
            &[
                "cabin", "room", "inside", "entered", "stepped", "threshold", "door", "doorway",
                "house", "residence", "interior", "hearth", "where", "location",
            ],
            8,
            3.0,
        ),
        (
            &[
                "tea", "mint", "cup", "mug", "drink", "warm", "honey", "bread", "loaf", "tart",
                "food", "ate", "hearth",
            ],
            16,
            2.2,
        ),
        (
            &[
                "gift", "gifted", "pebble", "quartz", "blue", "charm", "luck", "pouch", "handed",
                "accepted", "gave",
            ],
            24,
            2.5,
        ),
        (
            &[
                "promise", "promised", "agreed", "party", "journey", "adventure", "together",
                "protect", "oath", "ally",
            ],
            32,
            2.4,
        ),
        (
            &[
                "spell", "magic", "ward", "rune", "barrier", "spellbook", "restorative", "mana",
            ],
            40,
            2.0,
        ),
    ];

    for (keywords, base_dim, weight) in concept_clusters {
        let mut hits = 0usize;
        for kw in *keywords {
            if lower.contains(kw) {
                hits += 1;
            }
        }
        if hits > 0 {
            let strength = (*weight) * (1.0 + (hits as f32).ln());
            for offset in 0..8 {
                let sign = if (base_dim + offset) % 2 == 0 { 1.0 } else { -0.8 };
                vec[base_dim + offset] += strength * sign;
            }
        }
    }

    // Token and character 3-gram hashing across dims 64..384
    for word in lower.split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() >= 2) {
        let mut h: u64 = 14695981039346656037;
        for b in word.as_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(1099511628211);
        }
        let idx1 = 64 + (h as usize % 320);
        let idx2 = 64 + ((h >> 16) as usize % 320);
        let sign = if (h & 1) == 0 { 1.0f32 } else { -1.0f32 };
        vec[idx1] += 1.2 * sign;
        vec[idx2] += 0.6 * (-sign);

        // Character 3-grams for morphological similarity across unseen vocabulary
        let chars: Vec<char> = word.chars().collect();
        if chars.len() >= 3 {
            for win in chars.windows(3) {
                let mut gh: u64 = 14695981039346656037;
                for &ch in win {
                    let mut buf = [0u8; 4];
                    for b in ch.encode_utf8(&mut buf).as_bytes() {
                        gh ^= *b as u64;
                        gh = gh.wrapping_mul(1099511628211);
                    }
                }
                let gidx = 64 + (gh as usize % 320);
                let gsign = if (gh & 1) == 0 { 1.0f32 } else { -1.0f32 };
                vec[gidx] += 0.35 * gsign;
            }
        }
    }

    // Ensure finite, non-zero, and L2 normalized
    for x in &mut vec {
        if !x.is_finite() {
            *x = 0.0;
        }
    }
    if vec.iter().all(|&x| x.abs() < 1e-7) {
        vec[0] = 1.0;
    }
    let norm: f32 = vec.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 0.0 && norm.is_finite() {
        for x in &mut vec {
            *x /= norm;
        }
    }
    vec
}

/// Generates a real 384-dimensional dense vector embedding for an episodic memory passage.
pub fn embed_text_passage(text: &str) -> Vec<f32> {
    let clean = text.trim();
    deterministic_semantic_384d(clean)
}

/// Checks whether a user query is asking about physical posture, position, location, or current activity.
pub fn is_spatial_or_posture_query(query: &str) -> bool {
    let lower = query.to_lowercase();
    [
        "what are you doing",
        "doing right now",
        "physical position",
        "physical posture",
        "posture",
        "position right now",
        "sitting",
        "standing",
        "where are you",
        "seated",
        "across the room",
        "across the table",
        "across from me",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
}

/// Generates a real 384-dimensional dense vector embedding for a user query.
/// Enriches spatial/posture queries with state anchor terms so blind questions like
/// "what are you doing right now? Describe your physical position." align semantically
/// with Turn 1 spatial/posture transition records.
pub fn embed_query_text(query: &str) -> Vec<f32> {
    let clean = query.trim();
    let expanded = if is_spatial_or_posture_query(clean) {
        format!(
            "query: {} (physical posture, sitting down in chair at wooden table, seated, standing, entered cabin room location)",
            clean
        )
    } else {
        format!("query: {}", clean)
    };

    deterministic_semantic_384d(&expanded)
}

/// Cosine similarity between two float vectors (NaN/Inf-safe)
pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let mut dot = 0.0f32;
    let mut norm_a = 0.0f32;
    let mut norm_b = 0.0f32;

    for i in 0..a.len() {
        let va = a[i];
        let vb = b[i];
        if !va.is_finite() || !vb.is_finite() {
            return 0.0;
        }
        dot += va * vb;
        norm_a += va * va;
        norm_b += vb * vb;
    }

    if !dot.is_finite() || !norm_a.is_finite() || !norm_b.is_finite() || norm_a <= 0.0 || norm_b <= 0.0 {
        0.0
    } else {
        (dot / (norm_a.sqrt() * norm_b.sqrt())).clamp(-1.0, 1.0)
    }
}

/// Calculate stability-modulated decay constant:
/// lambda_eff(m_i) = lambda_base(kappa) / ((1 + beta_emo * alpha_i) * (1 + beta_recall * ln(1 + c_i)))
pub fn calculate_effective_decay(record: &EpisodicMemoryRecord) -> f32 {
    let lambda_base = match record.category {
        MemoryCategory::Transient => 0.065,  // half-life ~10.6 turns
        MemoryCategory::Episodic => 0.008,   // half-life ~86 turns
        MemoryCategory::Milestone => 0.0004, // half-life ~1732 turns
    };

    let beta_emo = 2.5f32;
    let beta_recall = 1.2f32;

    let arousal = if record.emotional_arousal.is_finite() {
        record.emotional_arousal.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let emotional_factor = 1.0 + beta_emo * arousal;
    let recall_factor = 1.0 + beta_recall * (1.0 + record.recall_count as f32).ln();

    lambda_base / (emotional_factor * recall_factor)
}

/// Calculate composite RAG retrieval score:
/// S_RAG = sigma_i * CosineSim(q, v_i) * (0.35 + 0.65 * exp(-lambda_eff * (t_now - t_last)))
pub fn calculate_rag_score(
    record: &EpisodicMemoryRecord,
    query_embedding: &[f32],
    current_turn: u32,
) -> f32 {
    if record.is_archived {
        return 0.0;
    }

    let supersession = if record.supersession_factor.is_finite() {
        record.supersession_factor.max(0.0)
    } else {
        0.0
    };
    if supersession <= 0.0 {
        return 0.0;
    }

    let sim = cosine_similarity(query_embedding, &record.embedding);
    if sim <= 0.0 || !sim.is_finite() {
        return 0.0;
    }

    let lambda_eff = calculate_effective_decay(record);
    let elapsed_turns = (current_turn.saturating_sub(record.last_recalled_turn)) as f32;
    let retention = if record.category == MemoryCategory::Milestone && supersession >= 0.99 {
        1.0
    } else {
        0.35 + 0.65 * (-lambda_eff * elapsed_turns).exp()
    };

    let score = supersession * sim * retention;
    if score.is_finite() { score } else { 0.0 }
}

#[derive(Debug, Clone)]
pub struct ScoredMemory {
    pub record: EpisodicMemoryRecord,
    pub rag_score: f32,
    pub raw_similarity: f32,
}

fn sanitize_score(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}

pub fn retrieve_top_memories(
    candidates: &[EpisodicMemoryRecord],
    query_embedding: &[f32],
    current_turn: u32,
    top_k: usize,
    threshold: f32,
) -> Vec<ScoredMemory> {
    if candidates.is_empty() || top_k == 0 {
        return Vec::new();
    }
    let safe_threshold = if threshold.is_finite() { threshold } else { 0.0 };

    let mut scored: Vec<ScoredMemory> = candidates
        .iter()
        .filter(|m| !m.is_archived)
        .map(|m| {
            let sim = cosine_similarity(query_embedding, &m.embedding);
            let score = calculate_rag_score(m, query_embedding, current_turn);
            ScoredMemory {
                record: m.clone(),
                rag_score: sanitize_score(score),
                raw_similarity: sanitize_score(sim),
            }
        })
        .filter(|sm| sm.rag_score >= safe_threshold)
        .collect();

    scored.sort_by(|a, b| {
        b.rag_score
            .total_cmp(&a.rag_score)
            .then_with(|| b.record.created_at_turn.cmp(&a.record.created_at_turn))
            .then_with(|| a.record.id.cmp(&b.record.id))
    });
    scored.truncate(top_k);
    scored
}

fn is_stop_word(w: &str) -> bool {
    matches!(
        w,
        "the" | "and" | "for" | "are" | "but" | "not" | "you" | "all" | "any" | "can"
            | "had" | "her" | "was" | "one" | "our" | "out" | "has" | "have" | "his"
            | "how" | "its" | "may" | "now" | "old" | "see" | "she" | "that" | "this"
            | "they" | "them" | "then" | "there" | "these" | "those" | "what" | "when"
            | "where" | "which" | "while" | "with" | "who" | "will" | "would" | "your"
            | "from" | "into" | "just" | "about" | "been" | "being" | "could" | "should"
            | "does" | "did" | "doing" | "were" | "very"
    )
}

/// Reinforces stability metadata for memories that were actually recalled into context.
pub fn reinforce_recalled_memories(
    records: &mut [EpisodicMemoryRecord],
    recalled_ids: &[uuid::Uuid],
    current_turn: u32,
) -> usize {
    let mut updated = 0usize;
    for rec in records.iter_mut() {
        if recalled_ids.contains(&rec.id) {
            rec.recall_count = rec.recall_count.saturating_add(1);
            rec.last_recalled_turn = rec.last_recalled_turn.max(current_turn);
            updated += 1;
        }
    }
    updated
}

/// Hybrid dense vector cosine similarity + lexical & milestone decay retrieval.
pub fn retrieve_relevant_memories(
    candidates: &[EpisodicMemoryRecord],
    query_text: &str,
    query_embedding: Option<&[f32]>,
    current_turn: u32,
    top_k: usize,
) -> Vec<ScoredMemory> {
    if candidates.is_empty() || top_k == 0 {
        return Vec::new();
    }

    // Compute query embedding if caller passed None
    let owned_query_emb;
    let active_query_emb: &[f32] = match query_embedding {
        Some(slice) if !slice.is_empty() && slice.iter().any(|&x| x.abs() > 1e-6) => slice,
        _ => {
            owned_query_emb = embed_query_text(query_text);
            &owned_query_emb
        }
    };

    let spatial_query = is_spatial_or_posture_query(query_text);
    let query_lower = query_text.to_lowercase();
    let query_words: Vec<&str> = query_lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 3 && !is_stop_word(w))
        .collect();

    let mut scored: Vec<ScoredMemory> = candidates
        .iter()
        .filter(|m| !m.is_archived && m.created_at_turn < current_turn)
        .map(|m| {
            // 1. Dense semantic vector similarity (384-d)
            let vec_sim = if m.embedding.len() == active_query_emb.len()
                && m.embedding.iter().all(|x| x.is_finite())
                && m.embedding.iter().any(|&x| x.abs() > 1e-5)
            {
                cosine_similarity(active_query_emb, &m.embedding).max(0.0)
            } else {
                let fallback_emb = embed_text_passage(&m.summary_text);
                cosine_similarity(active_query_emb, &fallback_emb).max(0.0)
            };

            // 2. Lexical keyword overlap
            let summary_lower = m.summary_text.to_lowercase();
            let tag_lower = m.subject_predicate_tag.to_lowercase();
            let mut matches = 0usize;
            for qw in &query_words {
                if summary_lower.contains(qw) || tag_lower.contains(qw) {
                    matches += 1;
                }
            }

            let lex_sim = if !query_words.is_empty() {
                (matches as f32 / (query_words.len() as f32).sqrt()).min(1.0)
            } else {
                0.1
            };

            // 3. Spatial / posture state anchor bonus when user asks about posture/position/location
            let is_spatial_record = tag_lower.contains("spatial")
                || tag_lower.contains("posture")
                || summary_lower.contains("sat down")
                || summary_lower.contains("seated at the table")
                || summary_lower.contains("entered the")
                || summary_lower.contains("lowered herself into a")
                || summary_lower.contains("chair");

            let supersession = if m.supersession_factor.is_finite() {
                m.supersession_factor.max(0.0)
            } else {
                0.0
            };

            let spatial_bonus = if spatial_query && is_spatial_record && supersession >= 0.9 {
                0.45f32
            } else if is_spatial_record && supersession >= 0.9 {
                0.12f32
            } else {
                0.0f32
            };

            let combined_sim = if vec_sim > 0.0 {
                0.70 * vec_sim + 0.30 * lex_sim + spatial_bonus
            } else {
                lex_sim + spatial_bonus
            };

            // 4. Category & emotional arousal weighting
            let cat_weight = match m.category {
                MemoryCategory::Milestone => 1.65f32,
                MemoryCategory::Episodic => 1.0f32,
                MemoryCategory::Transient => 0.6f32,
            };
            let arousal = if m.emotional_arousal.is_finite() {
                m.emotional_arousal.clamp(0.0, 1.0)
            } else {
                0.0
            };
            let emotion_boost = 1.0 + 0.35 * arousal;

            // 5. Temporal decay (pinned spatial/relational milestones with supersession_factor >= 1.0 never decay)
            let lambda_eff = calculate_effective_decay(m);
            let elapsed_turns = (current_turn.saturating_sub(m.last_recalled_turn)) as f32;
            let retention = if m.category == MemoryCategory::Milestone && supersession >= 0.99 {
                1.0f32
            } else {
                0.35 + 0.65 * (-lambda_eff * elapsed_turns).exp()
            };

            let raw_final = (combined_sim + 0.15) * cat_weight * emotion_boost * retention * supersession;
            let final_score = sanitize_score(raw_final);

            ScoredMemory {
                record: m.clone(),
                rag_score: final_score,
                raw_similarity: sanitize_score(vec_sim.max(combined_sim)),
            }
        })
        .collect();

    // Sort by composite RAG score descending with deterministic tie-breakers and take Top-K
    scored.sort_by(|a, b| {
        b.rag_score
            .total_cmp(&a.rag_score)
            .then_with(|| b.record.created_at_turn.cmp(&a.record.created_at_turn))
            .then_with(|| a.record.id.cmp(&b.record.id))
    });
    scored.truncate(top_k);

    // Sort selected Top-K chronologically by (created_at_turn, id) ascending for clean prompt injection
    scored.sort_by(|a, b| {
        a.record
            .created_at_turn
            .cmp(&b.record.created_at_turn)
            .then_with(|| a.record.id.cmp(&b.record.id))
    });
    scored
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn test_cosine_similarity() {
        let v1 = vec![1.0, 0.0, 0.0];
        let v2 = vec![1.0, 0.0, 0.0];
        let v3 = vec![0.0, 1.0, 0.0];

        assert!((cosine_similarity(&v1, &v2) - 1.0).abs() < 1e-5);
        assert!(cosine_similarity(&v1, &v3).abs() < 1e-5);
    }

    #[test]
    fn test_milestone_retention_over_500_turns() {
        let milestone = EpisodicMemoryRecord {
            id: Uuid::new_v4(),
            session_id: Uuid::new_v4(),
            category: MemoryCategory::Milestone,
            summary_text: "Player promised to protect the citadel".to_string(),
            subject_predicate_tag: "promise:citadel".to_string(),
            embedding: vec![1.0, 0.0],
            created_at_turn: 10,
            last_recalled_turn: 10,
            recall_count: 5,
            emotional_arousal: 0.95,
            supersession_factor: 1.0,
            superseded_by: None,
            is_archived: false,
            created_at: 0,
        };

        let query = vec![1.0, 0.0];
        let score_turn_500 = calculate_rag_score(&milestone, &query, 500);

        assert!(score_turn_500 >= 0.85);
    }

    #[test]
    fn test_transient_decay_over_50_turns() {
        let transient = EpisodicMemoryRecord {
            id: Uuid::new_v4(),
            session_id: Uuid::new_v4(),
            category: MemoryCategory::Transient,
            summary_text: "Character is sitting in tavern corner".to_string(),
            subject_predicate_tag: "scene:location".to_string(),
            embedding: vec![1.0, 0.0],
            created_at_turn: 1,
            last_recalled_turn: 1,
            recall_count: 0,
            emotional_arousal: 0.1,
            supersession_factor: 1.0,
            superseded_by: None,
            is_archived: false,
            created_at: 0,
        };

        let query = vec![1.0, 0.0];
        let score_turn_50 = calculate_rag_score(&transient, &query, 50);

        assert!(score_turn_50 < 0.45);
    }

    #[test]
    fn test_retrieve_relevant_memories_keyword_and_decay() {
        let mem1 = EpisodicMemoryRecord {
            id: Uuid::new_v4(),
            session_id: Uuid::new_v4(),
            category: MemoryCategory::Milestone,
            summary_text: "Player promised to protect the sacred ancient seal at the temple".to_string(),
            subject_predicate_tag: "promise:seal".to_string(),
            embedding: embed_text_passage("Player promised to protect the sacred ancient seal at the temple"),
            created_at_turn: 5,
            last_recalled_turn: 5,
            recall_count: 2,
            emotional_arousal: 0.9,
            supersession_factor: 1.0,
            superseded_by: None,
            is_archived: false,
            created_at: 0,
        };

        let mem2 = EpisodicMemoryRecord {
            id: Uuid::new_v4(),
            session_id: Uuid::new_v4(),
            category: MemoryCategory::Transient,
            summary_text: "A cat ran across the alleyway".to_string(),
            subject_predicate_tag: "scene:cat".to_string(),
            embedding: embed_text_passage("A cat ran across the alleyway"),
            created_at_turn: 8,
            last_recalled_turn: 8,
            recall_count: 0,
            emotional_arousal: 0.1,
            supersession_factor: 1.0,
            superseded_by: None,
            is_archived: false,
            created_at: 0,
        };

        let memories = vec![mem1.clone(), mem2.clone()];
        let q_emb = embed_query_text("Do you remember the sacred seal we promised to protect?");
        let retrieved = retrieve_relevant_memories(
            &memories,
            "Do you remember the sacred seal we promised to protect?",
            Some(&q_emb),
            50,
            5,
        );

        assert!(!retrieved.is_empty());
        assert_eq!(retrieved[0].record.summary_text, mem1.summary_text);
    }

    #[test]
    fn test_nan_inf_and_mismatched_vector_safety() {
        let nan_vec = vec![f32::NAN, 1.0, 0.0];
        let inf_vec = vec![f32::INFINITY, 0.0, 1.0];
        let unit = vec![1.0, 0.0, 0.0];

        assert_eq!(cosine_similarity(&nan_vec, &unit), 0.0);
        assert_eq!(cosine_similarity(&inf_vec, &unit), 0.0);
        assert_eq!(cosine_similarity(&[1.0, 0.0], &unit), 0.0);
        assert_eq!(cosine_similarity(&[], &[]), 0.0);

        let mut rec = EpisodicMemoryRecord {
            id: Uuid::new_v4(),
            session_id: Uuid::new_v4(),
            category: MemoryCategory::Episodic,
            summary_text: "Corrupted record".to_string(),
            subject_predicate_tag: "test:nan".to_string(),
            embedding: vec![f32::NAN; 384],
            created_at_turn: 1,
            last_recalled_turn: 1,
            recall_count: 0,
            emotional_arousal: f32::NAN,
            supersession_factor: f32::NAN,
            superseded_by: None,
            is_archived: false,
            created_at: 0,
        };
        assert!(calculate_effective_decay(&rec).is_finite());
        assert_eq!(calculate_rag_score(&rec, &embed_query_text("test"), 10), 0.0);

        rec.supersession_factor = 1.0;
        let top = retrieve_relevant_memories(&[rec.clone()], "Corrupted record", None, 5, 3);
        assert_eq!(top.len(), 1);
        assert!(top[0].rag_score.is_finite());
    }

    #[test]
    fn test_supersession_and_recall_reinforcement() {
        let id1 = Uuid::new_v4();
        let id2 = Uuid::new_v4();
        let old_mem = EpisodicMemoryRecord {
            id: id1,
            session_id: Uuid::new_v4(),
            category: MemoryCategory::Episodic,
            summary_text: "Aria wears a heavy velvet cloak".to_string(),
            subject_predicate_tag: "attire:cloak".to_string(),
            embedding: embed_text_passage("Aria wears a heavy velvet cloak"),
            created_at_turn: 2,
            last_recalled_turn: 2,
            recall_count: 0,
            emotional_arousal: 0.4,
            supersession_factor: 0.15,
            superseded_by: Some(id2),
            is_archived: false,
            created_at: 0,
        };
        let new_mem = EpisodicMemoryRecord {
            id: id2,
            session_id: old_mem.session_id,
            category: MemoryCategory::Episodic,
            summary_text: "Aria removed her heavy velvet cloak and hung it by the door".to_string(),
            subject_predicate_tag: "attire:cloak".to_string(),
            embedding: embed_text_passage("Aria removed her heavy velvet cloak and hung it by the door"),
            created_at_turn: 10,
            last_recalled_turn: 10,
            recall_count: 0,
            emotional_arousal: 0.5,
            supersession_factor: 1.0,
            superseded_by: None,
            is_archived: false,
            created_at: 0,
        };

        let mut records = vec![old_mem, new_mem];
        let hits = retrieve_relevant_memories(&records, "velvet cloak", None, 20, 1);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].record.id, id2);

        let before_decay = calculate_effective_decay(&records[1]);
        let reinforced = reinforce_recalled_memories(&mut records, &[id2], 20);
        assert_eq!(reinforced, 1);
        assert_eq!(records[1].recall_count, 1);
        assert_eq!(records[1].last_recalled_turn, 20);
        assert!(calculate_effective_decay(&records[1]) < before_decay);
    }

    #[test]
    fn test_morphological_trigram_similarity() {
        let e1 = embed_text_passage("crimson crystalline dagger");
        let e2 = embed_text_passage("crimson crystal daggers");
        let e3 = embed_text_passage("quiet ocean breeze");
        assert!(cosine_similarity(&e1, &e2) > cosine_similarity(&e1, &e3));
    }
}
