use crate::memory::decay::{cosine_similarity, embed_text_passage};
use crate::memory::dreaming::{
    apply_state_patch, detect_narrative_clothing_change, detect_narrative_posture_change,
    detect_narrative_scene_change, execute_dreaming_consolidation, parse_all_memory_ops,
    parse_state_patch,
};
use crate::memory::types::{
    CoreMemoryState, EpisodicMemoryRecord, ExtractedMemoryOp, MemoryCategory,
};
use crate::memory::wardrobe_fsm::{GarmentStatus, WardrobeMutationEngine};
use crate::storage::writer_actor::LowPrioDbWrite;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tokio::sync::{mpsc, watch};
use uuid::Uuid;

pub struct MemoryWorkerJob {
    pub session_id: Uuid,
    pub turn_index: u32,
    pub user_input: String,
    pub thought_block: String,
    pub character_reply: String,
}

#[derive(Default)]
struct SessionTracker {
    turn_counter: u32,
    core_state: CoreMemoryState,
    episodic_cache: Vec<EpisodicMemoryRecord>,
}

pub struct MemoryWorkerProcessor {
    sessions: HashMap<Uuid, SessionTracker>,
}

impl MemoryWorkerProcessor {
    pub fn new() -> Self {
        Self {
            sessions: HashMap::new(),
        }
    }

    pub async fn process_job(
        &mut self,
        job: MemoryWorkerJob,
        core_state_tx: &watch::Sender<Arc<CoreMemoryState>>,
        low_prio_db_tx: &mpsc::Sender<LowPrioDbWrite>,
    ) {
        let tracker = self.sessions.entry(job.session_id).or_default();
        tracker.turn_counter = tracker.turn_counter.saturating_add(1);

        // 1. Parse STATE_PATCH from thought_block OR character_reply
        let mut patch = parse_state_patch(&job.thought_block);
        let reply_patch = parse_state_patch(&job.character_reply);
        if patch.character_attire.is_none() {
            patch.character_attire = reply_patch.character_attire;
        }
        if patch.mood.is_none() {
            patch.mood = reply_patch.mood;
        }
        if patch.trust_delta.is_none() {
            patch.trust_delta = reply_patch.trust_delta;
        }
        if patch.scene.is_none() {
            patch.scene = reply_patch.scene;
        }
        if patch.character_posture.is_none() {
            patch.character_posture = reply_patch.character_posture;
        }
        if patch.user_posture.is_none() {
            patch.user_posture = reply_patch.user_posture;
        }
        if patch.user_attire.is_none() {
            patch.user_attire = reply_patch.user_attire;
        }

        if patch.scene.is_none() {
            if let Some(detected_scene) = detect_narrative_scene_change(&job.character_reply)
                .or_else(|| detect_narrative_scene_change(&job.user_input))
            {
                patch.scene = Some(detected_scene);
            }
        }
        if patch.character_posture.is_none() {
            if let Some(detected_pos) = detect_narrative_posture_change(&job.character_reply)
                .or_else(|| detect_narrative_posture_change(&job.user_input))
            {
                patch.character_posture = Some(detected_pos);
            }
        }
        if patch.character_attire.is_none() {
            if let Some(detected_clo) = detect_narrative_clothing_change(&job.character_reply) {
                patch.character_attire = Some(detected_clo);
            }
        }
        if patch.user_attire.is_none() {
            if let Some(detected_u_clo) = detect_narrative_clothing_change(&job.user_input) {
                patch.user_attire = Some(detected_u_clo);
            }
        }

        // Only adopt watch channel snapshot if it belongs to this session (or is uninitialized)
        let watched = core_state_tx.borrow().clone();
        let mut current_core = if watched.session_id == job.session_id || watched.session_id == Uuid::nil() {
            (*watched).clone()
        } else {
            tracker.core_state.clone()
        };

        current_core.session_id = job.session_id;
        current_core.turn_index = job.turn_index;
        apply_state_patch(&mut current_core, patch);

        let has_attire_tag = job.thought_block.to_ascii_uppercase().contains("@ATTIRE:")
            || job.character_reply.to_ascii_uppercase().contains("@ATTIRE:");
        if !current_core.garment_slots.is_empty()
            || !current_core.user_garment_slots.is_empty()
            || has_attire_tag
        {
            WardrobeMutationEngine::apply_piggyback_tag(
                &job.thought_block,
                &mut current_core.garment_slots,
                &mut current_core.user_garment_slots,
                job.turn_index,
            );
            WardrobeMutationEngine::apply_piggyback_tag(
                &job.character_reply,
                &mut current_core.garment_slots,
                &mut current_core.user_garment_slots,
                job.turn_index,
            );
            if !current_core.garment_slots.is_empty() {
                WardrobeMutationEngine::scan_prose_for_mutations(
                    &job.character_reply,
                    &mut current_core.garment_slots,
                    job.turn_index,
                );
                let active_items: Vec<String> = current_core
                    .garment_slots
                    .iter()
                    .filter(|s| s.status != GarmentStatus::Removed)
                    .map(|s| s.canonical_name.clone())
                    .collect();
                current_core.character_attire = if active_items.is_empty() {
                    "Completely undressed / naked".to_string()
                } else {
                    active_items.join(", ")
                };
            }
            if !current_core.user_garment_slots.is_empty() {
                let active_items: Vec<String> = current_core
                    .user_garment_slots
                    .iter()
                    .filter(|s| s.status != GarmentStatus::Removed)
                    .map(|s| s.canonical_name.clone())
                    .collect();
                current_core.user_attire = if active_items.is_empty() {
                    "Completely undressed / naked".to_string()
                } else {
                    active_items.join(", ")
                };
            }
        }

        tracker.core_state = current_core.clone();

        // Publish updated core state to watch channel only if active session matches
        let active_session = core_state_tx.borrow().session_id;
        if active_session == job.session_id || active_session == Uuid::nil() {
            let _ = core_state_tx.send(Arc::new(current_core.clone()));
        }

        // Persist snapshot to SQLite
        let _ = low_prio_db_tx
            .send(LowPrioDbWrite::SaveCoreMemory {
                session_id: job.session_id,
                state: current_core,
                message_id: Uuid::new_v4(),
            })
            .await;

        // 2. Parse MEMORY_OP operations from thought block with deduplication
        let ops = parse_all_memory_ops(&job.thought_block);
        let mut new_records = Vec::new();
        let now_ms = chrono::Utc::now().timestamp_millis();

        for op in ops {
            let (category, text, arousal, tag) = match op {
                ExtractedMemoryOp::SaveEpisodic(fact) => (
                    MemoryCategory::Episodic,
                    fact,
                    0.5f32,
                    "memory_op:fact".to_string(),
                ),
                ExtractedMemoryOp::SaveMilestone(milestone) => (
                    MemoryCategory::Milestone,
                    milestone,
                    0.9f32,
                    "memory_op:milestone".to_string(),
                ),
                ExtractedMemoryOp::None => continue,
            };

            let clean_text = text.trim();
            if clean_text.is_empty() {
                continue;
            }

            let emb = embed_text_passage(clean_text);
            let is_dup = tracker.episodic_cache.iter().chain(new_records.iter()).any(|existing: &EpisodicMemoryRecord| {
                !existing.is_archived
                    && existing.category == category
                    && (existing.summary_text.eq_ignore_ascii_case(clean_text)
                        || cosine_similarity(&existing.embedding, &emb) >= 0.94)
            });
            if is_dup {
                continue;
            }

            new_records.push(EpisodicMemoryRecord {
                id: Uuid::new_v4(),
                session_id: job.session_id,
                category,
                summary_text: clean_text.to_string(),
                subject_predicate_tag: tag,
                embedding: emb,
                created_at_turn: job.turn_index,
                last_recalled_turn: job.turn_index,
                recall_count: 0,
                emotional_arousal: arousal,
                supersession_factor: 1.0,
                superseded_by: None,
                is_archived: false,
                created_at: now_ms,
            });
        }

        if !new_records.is_empty() {
            tracker.episodic_cache.extend(new_records.clone());
            let _ = low_prio_db_tx
                .send(LowPrioDbWrite::UpsertEpisodicMemories {
                    records: new_records,
                })
                .await;
        }

        // 3. Periodic Dreaming Consolidation Pass every 15 turns for this session
        if tracker.turn_counter % 15 == 0 && tracker.episodic_cache.len() >= 2 {
            let pre_archived: HashSet<Uuid> = tracker
                .episodic_cache
                .iter()
                .filter(|r| r.is_archived)
                .map(|r| r.id)
                .collect();
            let pre_superseded: HashSet<Uuid> = tracker
                .episodic_cache
                .iter()
                .filter(|r| r.superseded_by.is_some())
                .map(|r| r.id)
                .collect();

            let input = std::mem::take(&mut tracker.episodic_cache);
            let consolidated = execute_dreaming_consolidation(input);

            for rec in &consolidated.updated_records {
                if rec.is_archived && !pre_archived.contains(&rec.id) {
                    let _ = low_prio_db_tx
                        .send(LowPrioDbWrite::ArchiveMemory { id: rec.id })
                        .await;
                } else if let Some(newer_id) = rec.superseded_by {
                    if !pre_superseded.contains(&rec.id) {
                        let _ = low_prio_db_tx
                            .send(LowPrioDbWrite::MarkSuperseded {
                                older_id: rec.id,
                                newer_id,
                            })
                            .await;
                    }
                }
            }

            tracker.episodic_cache = consolidated
                .updated_records
                .into_iter()
                .filter(|r| !r.is_archived)
                .collect();
        }

        if tracker.episodic_cache.len() > 500 {
            let overflow = tracker.episodic_cache.len() - 500;
            tracker.episodic_cache.drain(0..overflow);
        }
    }
}

pub struct MemoryWorker;

impl MemoryWorker {
    /// Spawn the background memory worker listening on `worker_rx`
    pub fn spawn(
        mut worker_rx: mpsc::Receiver<MemoryWorkerJob>,
        core_state_tx: watch::Sender<Arc<CoreMemoryState>>,
        low_prio_db_tx: mpsc::Sender<LowPrioDbWrite>,
    ) {
        tokio::spawn(async move {
            let mut processor = MemoryWorkerProcessor::new();
            while let Some(job) = worker_rx.recv().await {
                processor
                    .process_job(job, &core_state_tx, &low_prio_db_tx)
                    .await;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::wardrobe_fsm::{BodyZone, GarmentSlot};

    #[tokio::test]
    async fn test_worker_state_patch_dedup_and_session_isolation() {
        let sess_a = Uuid::new_v4();
        let sess_b = Uuid::new_v4();
        let mut init_a = CoreMemoryState::default();
        init_a.session_id = sess_a;
        init_a.garment_slots.push(GarmentSlot {
            slot_id: "slot_0".to_string(),
            canonical_name: "Velvet cloak".to_string(),
            noun_anchors: vec!["cloak".to_string()],
            body_zone: BodyZone::UpperTorsoAndBust,
            sensory_clause: None,
            status: GarmentStatus::Worn,
            last_mutated_turn: 0,
        });

        let (core_tx, core_rx) = watch::channel(Arc::new(init_a));
        let (db_tx, mut db_rx) = mpsc::channel(64);
        let mut proc = MemoryWorkerProcessor::new();

        // Turn 1 in Session A: mood, trust, attire, and memory op
        proc.process_job(
            MemoryWorkerJob {
                session_id: sess_a,
                turn_index: 1,
                user_input: "Hello".to_string(),
                thought_block: "STATE_PATCH: [mood=\"Curious\", trust_delta=+15.0]\n@ATTIRE: char.cloak=removed\n[MEMORY_OP: FACT: User likes Earl Grey tea]".to_string(),
                character_reply: "*She smiled.*".to_string(),
            },
            &core_tx,
            &db_tx,
        )
        .await;

        let state_after_1 = core_rx.borrow().clone();
        assert_eq!(state_after_1.current_mood, "Curious");
        assert!((state_after_1.trust_score - 15.0).abs() < 1e-5);
        assert_eq!(state_after_1.garment_slots[0].status, GarmentStatus::Removed);

        // Turn 2 in Session A: duplicate FACT must not emit another UpsertEpisodicMemories
        proc.process_job(
            MemoryWorkerJob {
                session_id: sess_a,
                turn_index: 2,
                user_input: "Still tea?".to_string(),
                thought_block: "[MEMORY_OP: FACT: User likes Earl Grey tea]".to_string(),
                character_reply: "*She nods.*".to_string(),
            },
            &core_tx,
            &db_tx,
        )
        .await;

        // Turn 1 in Session B must NOT overwrite active watch channel for Session A or inherit Session A's mood
        proc.process_job(
            MemoryWorkerJob {
                session_id: sess_b,
                turn_index: 1,
                user_input: "Hi".to_string(),
                thought_block: "STATE_PATCH: [mood=\"Fierce\"]".to_string(),
                character_reply: "*Glaring.*".to_string(),
            },
            &core_tx,
            &db_tx,
        )
        .await;

        // Watch channel still belongs to Session A with Curious mood
        assert_eq!(core_rx.borrow().session_id, sess_a);
        assert_eq!(core_rx.borrow().current_mood, "Curious");

        let mut upsert_count = 0usize;
        while let Ok(msg) = db_rx.try_recv() {
            if let LowPrioDbWrite::UpsertEpisodicMemories { records } = msg {
                upsert_count += records.len();
            }
        }
        assert_eq!(upsert_count, 1, "Duplicate FACT should have been deduplicated");
    }

    #[tokio::test]
    async fn test_worker_periodic_consolidation_every_15_turns() {
        let sess = Uuid::new_v4();
        let mut init = CoreMemoryState::default();
        init.session_id = sess;
        let (core_tx, _core_rx) = watch::channel(Arc::new(init));
        let (db_tx, mut db_rx) = mpsc::channel(128);
        let mut proc = MemoryWorkerProcessor::new();

        // Seed two duplicate-tag records with same semantic tag and high similarity
        let id_old = Uuid::new_v4();
        let id_new = Uuid::new_v4();
        let tracker = proc.sessions.entry(sess).or_default();
        let emb = embed_text_passage("Aria stepped into the library");
        tracker.episodic_cache.push(EpisodicMemoryRecord {
            id: id_old,
            session_id: sess,
            category: MemoryCategory::Episodic,
            summary_text: "Aria stepped into the library".to_string(),
            subject_predicate_tag: "spatial:loc".to_string(),
            embedding: emb.clone(),
            created_at_turn: 1,
            last_recalled_turn: 1,
            recall_count: 0,
            emotional_arousal: 0.4,
            supersession_factor: 1.0,
            superseded_by: None,
            is_archived: false,
            created_at: 1000,
        });
        tracker.episodic_cache.push(EpisodicMemoryRecord {
            id: id_new,
            session_id: sess,
            category: MemoryCategory::Episodic,
            summary_text: "Aria stepped into the library".to_string(),
            subject_predicate_tag: "spatial:loc".to_string(),
            embedding: emb,
            created_at_turn: 2,
            last_recalled_turn: 2,
            recall_count: 1,
            emotional_arousal: 0.4,
            supersession_factor: 1.0,
            superseded_by: None,
            is_archived: false,
            created_at: 2000,
        });
        tracker.turn_counter = 14;

        proc.process_job(
            MemoryWorkerJob {
                session_id: sess,
                turn_index: 15,
                user_input: "hi".to_string(),
                thought_block: "[MEMORY_OP: NONE]".to_string(),
                character_reply: "hello".to_string(),
            },
            &core_tx,
            &db_tx,
        )
        .await;

        let mut archived = Vec::new();
        while let Ok(msg) = db_rx.try_recv() {
            if let LowPrioDbWrite::ArchiveMemory { id } = msg {
                archived.push(id);
            }
        }
        assert_eq!(archived, vec![id_old]);
    }
}
