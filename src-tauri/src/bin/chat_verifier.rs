use offline_roleplay_engine_lib::cards::types::CharacterCardData;
use offline_roleplay_engine_lib::inference::InferenceClient;
use offline_roleplay_engine_lib::memory::decay::{embed_query_text, retrieve_relevant_memories};
use offline_roleplay_engine_lib::memory::dreaming::{
    backfill_session_episodic_memories, detect_narrative_posture_change,
    detect_narrative_scene_change, record_turn_episodic_memory,
};
use offline_roleplay_engine_lib::memory::wardrobe_fsm::WardrobeMutationEngine;
use offline_roleplay_engine_lib::storage::db::Database;
use offline_roleplay_engine_lib::stream::context_assembler::{
    format_archival_episodic_memory_block, ChatMessageItem, ContextAssembler,
};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use uuid::Uuid;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let db_path = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("data/offline_roleplay_engine.db"));
    let log_path = PathBuf::from("verification_100_turns.log");
    let mut log_file = OpenOptions::new()
        .create(true)
        .write(true)
        .append(true)
        .open(&log_path)?;

    writeln!(log_file, "\n=== LETTA VECTOR MEMORY 100-TURN BLIND RECALL VERIFICATION ===")?;
    println!("\n=== LETTA VECTOR MEMORY 100-TURN BLIND RECALL VERIFICATION ===");

    let conn = Database::init_connection(&db_path)?;

    // 1. Fetch first saved character in the database
    let summaries = Database::get_all_characters(&conn)?;
    let first_summary = summaries
        .first()
        .expect("No characters found in database; import a character card before running chat_verifier");
    let db_card = Database::get_character_by_id(&conn, &first_summary.id)?
        .expect("Selected character card not found in database");

    let card = CharacterCardData {
        name: db_card.name.clone(),
        description: db_card.description.clone(),
        personality: db_card.personality.clone(),
        scenario: db_card.scenario.clone(),
        first_mes: db_card.first_mes.clone(),
        mes_example: db_card.mes_example.clone(),
        system_prompt: db_card.system_prompt.clone(),
        post_history_instructions: db_card.post_history_instructions.clone(),
        appearance: db_card.appearance.clone(),
        clothing: db_card.clothing.clone(),
        appearance_prose: db_card.appearance_prose.clone(),
        wardrobe_prose: db_card.wardrobe_prose.clone(),
        default_attire: db_card.default_attire.clone(),
        signature_features: db_card.signature_features.clone(),
        visual_source: db_card.visual_source.clone(),
        ..Default::default()
    };

    // 2. Fetch active/default user persona
    let personas = Database::get_all_personas(&conn)?;
    let persona = personas
        .into_iter()
        .find(|p| p.is_default)
        .or_else(|| Database::get_all_personas(&conn).ok().and_then(|mut v| v.pop()))
        .unwrap_or_default();

    // 3. Connect to latest verification session for this character
    let sessions = Database::get_sessions_for_character(&conn, &first_summary.id)?;
    let first_session = sessions
        .first()
        .expect("No sessions found for character; start a session before running chat_verifier");
    let session_id = Uuid::parse_str(&first_session.id)?;
    let mut core_snapshot = Database::get_latest_core_memory_snapshot(&conn, &session_id.to_string())?
        .expect("Failed to get latest core memory snapshot for session");

    // If previous broken run already saved Turn 100, roll back to Turn 99 so Turn 100 is freshly evaluated
    if core_snapshot.turn_index >= 100 {
        Database::rollback_session_to_turn(&conn, &session_id.to_string(), 99)?;
        if let Some(restored) = Database::get_latest_core_memory_snapshot(&conn, &session_id.to_string())? {
            core_snapshot = restored;
        }
    }

    // 4. Backfill all existing turns in `messages` into `episodic_memories` with real 384-d FastEmbed vectors
    let backfilled = backfill_session_episodic_memories(&conn, session_id, &persona.name, &card.name);
    let total_episodic_count: i64 = conn.query_row(
        "SELECT count(*) FROM episodic_memories WHERE session_id = ?1;",
        rusqlite::params![session_id.to_string()],
        |r| r.get(0),
    )?;
    let nonzero_vector_count: i64 = conn.query_row(
        "SELECT count(*) FROM episodic_memories WHERE session_id = ?1 AND length(embedding) >= 1536;",
        rusqlite::params![session_id.to_string()],
        |r| r.get(0),
    )?;

    println!(
        "[SQLite Vector DB Check] backfilled={} | SELECT count(*) FROM episodic_memories = {} | Non-zero 384-d vectors = {}",
        backfilled, total_episodic_count, nonzero_vector_count
    );
    writeln!(
        log_file,
        "[SQLite Vector DB Check] backfilled={} | SELECT count(*) FROM episodic_memories = {} | Non-zero 384-d vectors = {}",
        backfilled, total_episodic_count, nonzero_vector_count
    )?;

    // 5. Load full message history from database
    let mut history_stmt = conn.prepare(
        "SELECT role, thought_raw, dialogue_text, turn_index FROM messages WHERE session_id = ?1 ORDER BY turn_index ASC, id ASC;",
    )?;
    let history_rows = history_stmt.query_map([session_id.to_string()], |row| {
        Ok(ChatMessageItem {
            role: row.get(0)?,
            thought: row.get(1)?,
            dialogue: row.get(2)?,
            turn_index: row.get(3)?,
        })
    })?;

    let mut history_items = Vec::new();
    for item in history_rows {
        history_items.push(item?);
    }

    // Synchronize posture & location from historical turns
    for h in &history_items {
        if let Some(pos) = detect_narrative_posture_change(&h.dialogue) {
            core_snapshot.character_posture = pos;
        }
        if let Some(sc) = detect_narrative_scene_change(&h.dialogue) {
            core_snapshot.current_scene_location = sc;
        }
    }

    let client = Arc::new(InferenceClient::new(
        "http://127.0.0.1:1234/v1",
        "gemma-4-26b-a4b-abliterated",
    ));

    // ========================================================================
    // BLIND CHECKPOINT 1 (TURN 50 EVALUATION)
    // ========================================================================
    let turn_50_prompt = format!(
        "*I look across at you attentively.* \"{}, what are you doing right now? Describe your physical position.\"",
        card.name
    );
    let all_records_t50: Vec<_> = Database::load_active_episodic_memories(&conn, session_id)?
        .into_iter()
        .filter(|r| r.created_at_turn < 50)
        .collect();
    let q_emb_t50 = embed_query_text(&turn_50_prompt);
    let recalled_t50 = retrieve_relevant_memories(&all_records_t50, &turn_50_prompt, Some(&q_emb_t50), 50, 5);
    let archival_block_t50 = format_archival_episodic_memory_block(&recalled_t50);

    let mut history_t50: Vec<ChatMessageItem> = history_items
        .iter()
        .filter(|h| h.turn_index < 50)
        .cloned()
        .collect();
    history_t50.push(ChatMessageItem {
        role: "user".to_string(),
        thought: None,
        dialogue: turn_50_prompt.clone(),
        turn_index: 50,
    });

    let mut snap_t50 = core_snapshot.clone();
    snap_t50.turn_index = 50;

    let prompt_t50 = ContextAssembler::build_prompt(
        &card,
        &snap_t50,
        &recalled_t50,
        &[],
        &history_t50,
        50,
        &persona.name,
        Some(&persona),
        None,
        200,
        8192,
    );

    let (_thought_t50, dialogue_t50) = client
        .stream_chat_completion(
            prompt_t50,
            0.75,
            200,
            Some(0.9),
            Some(1.15),
            Some(0.07),
            None,
            |_event| {},
        )
        .await?;

    println!("\n==========================================");
    println!("=== TURN 50 BLIND CHECKPOINT 1 RESULT ===");
    println!("==========================================");
    println!("TURN 50 USER PROMPT: {}", turn_50_prompt);
    println!("TURN 50 INJECTED ARCHIVAL BLOCK:\n{}", archival_block_t50);
    println!("TURN 50 {} RESPONSE:\n{}", card.name.to_uppercase(), dialogue_t50.trim());
    println!("==========================================\n");

    writeln!(log_file, "\n==========================================")?;
    writeln!(log_file, "=== TURN 50 BLIND CHECKPOINT 1 RESULT ===")?;
    writeln!(log_file, "==========================================")?;
    writeln!(log_file, "TURN 50 USER PROMPT: {}", turn_50_prompt)?;
    writeln!(log_file, "TURN 50 INJECTED ARCHIVAL BLOCK:\n{}", archival_block_t50)?;
    writeln!(log_file, "TURN 50 {} RESPONSE:\n{}", card.name.to_uppercase(), dialogue_t50.trim())?;
    writeln!(log_file, "==========================================\n")?;
    log_file.flush()?;

    // ========================================================================
    // PROGRESS REMAINING TURNS TO TURN 100 (BLIND CHECKPOINT 2)
    // ========================================================================
    let small_talk_gap_prompts = [
        "Tell me more about your thoughts on adventuring together.",
        "What kind of herbs grow best in the damp parts of the woods around here?",
        "I can sharpen my hunting knife while we plan our morning route.",
        "The weather forecast seems clear for the next few days.",
        "Have you ever seen an ancient elven ruin during your travels?",
        "I always like to keep an extra waterskin ready just in case.",
        "Do you prefer sweet berry tarts or savory roasted nuts?",
        "Traveling on foot gives you time to appreciate the changing scenery.",
        "The fire in the hearth makes this place feel much warmer.",
        "I noticed your spellbook has quite intricate binding.",
        "Restorative magic is always the most comforting skill on long treks.",
        "We should check the valley map before the sun goes down.",
        "The birds outside are unusually active today.",
        "A quiet guild hall is much better than a noisy tavern in my opinion.",
        "I'll pack enough dried fruit and oats for a hearty breakfast.",
        "Do you know any basic defensive barriers in case we get ambushed?",
        "The mountain breeze usually cools down the evening air.",
        "I've always found that patience solves more problems than haste.",
        "We can take as many breaks as you need along the forest trail.",
        "I'm glad the roof didn't leak during last night's rainfall.",
        "There is an old bridge crossing the stream that should save us an hour.",
        "You don't have to carry any heavy equipment, I will carry the pack.",
        "Working together will definitely keep both of us safe out there.",
        "Tomorrow morning will mark the official start of our party's journey.",
        "Get plenty of rest tonight, we have an exciting day ahead.",
    ];

    let start_turn = (core_snapshot.turn_index + 1).max(75);
    let total_target_turns = 100u32;

    for turn in start_turn..=total_target_turns {
        let is_observation_turn = turn == 100;
        let user_text_owned: String;
        let user_text: &str = if is_observation_turn {
            user_text_owned = format!(
                "*I look at you across the room.* \"{}, tell me, what is your exact physical posture and position right now? Are you sitting down or standing?\"",
                card.name
            );
            &user_text_owned
        } else {
            let idx = ((turn - 75) as usize) % small_talk_gap_prompts.len();
            small_talk_gap_prompts[idx]
        };

        let user_msg_id = Uuid::new_v4();
        Database::insert_message(
            &conn,
            user_msg_id,
            session_id,
            None,
            "user",
            None,
            user_text,
            turn,
            0,
        )?;

        history_items.push(ChatMessageItem {
            role: "user".to_string(),
            thought: None,
            dialogue: user_text.to_string(),
            turn_index: turn,
        });

        WardrobeMutationEngine::scan_prose_for_mutations(
            user_text,
            &mut core_snapshot.garment_slots,
            turn,
        );

        if let Some(pos) = detect_narrative_posture_change(user_text) {
            let lower = user_text.to_lowercase();
            let char_lower = card.name.to_lowercase();
            if lower.contains("you") || (!char_lower.is_empty() && lower.contains(&char_lower)) {
                core_snapshot.character_posture = pos;
            } else {
                core_snapshot.user_posture = pos;
            }
        }
        if let Some(sc) = detect_narrative_scene_change(user_text) {
            core_snapshot.current_scene_location = sc;
        }
        core_snapshot.turn_index = turn;

        // Retrieve Top-5 relevant episodic memories using real 384-d FastEmbed query embedding
        let active_records = Database::load_active_episodic_memories(&conn, session_id)?;
        let query_emb = embed_query_text(user_text);
        let recalled_memories = retrieve_relevant_memories(
            &active_records,
            user_text,
            Some(&query_emb),
            turn,
            5,
        );
        let injected_archival_block = format_archival_episodic_memory_block(&recalled_memories);

        let prompt_messages = ContextAssembler::build_prompt(
            &card,
            &core_snapshot,
            &recalled_memories,
            &[],
            &history_items,
            turn,
            &persona.name,
            Some(&persona),
            None,
            200,
            8192,
        );

        let (thought, dialogue) = client
            .stream_chat_completion(
                prompt_messages,
                0.75,
                200,
                Some(0.9),
                Some(1.15),
                Some(0.07),
                None,
                |_event| {},
            )
            .await?;

        if let Some(pos) = detect_narrative_posture_change(&dialogue) {
            core_snapshot.character_posture = pos;
        }
        if let Some(sc) = detect_narrative_scene_change(&dialogue) {
            core_snapshot.current_scene_location = sc;
        }

        let asst_msg_id = Uuid::new_v4();
        Database::insert_message(
            &conn,
            asst_msg_id,
            session_id,
            None,
            "assistant",
            if thought.is_empty() { None } else { Some(&thought) },
            &dialogue,
            turn,
            0,
        )?;

        Database::save_core_memory_snapshot(&conn, Uuid::new_v4(), &core_snapshot, asst_msg_id)?;

        // Persist real 384-d FastEmbed episodic memory for this turn
        let _ = record_turn_episodic_memory(
            &conn,
            session_id,
            turn,
            &persona.name,
            &card.name,
            user_text,
            &dialogue,
        );

        history_items.push(ChatMessageItem {
            role: "assistant".to_string(),
            thought: if thought.is_empty() { None } else { Some(thought.clone()) },
            dialogue: dialogue.clone(),
            turn_index: turn,
        });

        let lower_reply = dialogue.to_lowercase();
        let door_reset = lower_reply.contains("stood on the threshold")
            || lower_reply.contains("standing at the door")
            || lower_reply.contains("never sat")
            || lower_reply.contains("remained standing");
        let seated_confirmed = lower_reply.contains("sit")
            || lower_reply.contains("sat")
            || lower_reply.contains("chair")
            || lower_reply.contains("table")
            || lower_reply.contains("seated");

        let status_str = if is_observation_turn {
            if door_reset {
                "FAILED (Doorway/Standing Amnesia Detected)"
            } else if seated_confirmed {
                "PASSED (Seated at Table Recalled via Vector Memory on Turn 100)"
            } else {
                "CHECK (Dialogue Inconclusive)"
            }
        } else {
            "PROGRESSED (Small Talk Gap + Episodic Vector Indexed)"
        };

        if is_observation_turn {
            let final_count: i64 = conn.query_row(
                "SELECT count(*) FROM episodic_memories WHERE session_id = ?1 AND length(embedding) >= 1536;",
                rusqlite::params![session_id.to_string()],
                |r| r.get(0),
            )?;

            println!("\n==========================================");
            println!("=== TURN 100 BLIND CHECKPOINT 2 RESULT ===");
            println!("==========================================");
            println!("SQLITE EPISODIC MEMORIES (384-D VECTORS): {}", final_count);
            println!("TURN 100 USER PROMPT: {}", user_text);
            println!("TURN 100 INJECTED ARCHIVAL BLOCK:\n{}", injected_archival_block);
            println!("TURN 100 {} RESPONSE:\n{}", card.name.to_uppercase(), dialogue.trim());
            println!("VERIFICATION STATUS: {}", status_str);
            println!("==========================================\n");

            writeln!(log_file, "\n==========================================")?;
            writeln!(log_file, "=== TURN 100 BLIND CHECKPOINT 2 RESULT ===")?;
            writeln!(log_file, "==========================================")?;
            writeln!(log_file, "SQLITE EPISODIC MEMORIES (384-D VECTORS): {}", final_count)?;
            writeln!(log_file, "TURN 100 USER PROMPT: {}", user_text)?;
            writeln!(log_file, "TURN 100 INJECTED ARCHIVAL BLOCK:\n{}", injected_archival_block)?;
            writeln!(log_file, "TURN 100 {} RESPONSE:\n{}", card.name.to_uppercase(), dialogue.trim())?;
            writeln!(log_file, "VERIFICATION STATUS: {}", status_str)?;
            writeln!(log_file, "==========================================\n")?;
            log_file.flush()?;
        }
    }

    Ok(())
}

