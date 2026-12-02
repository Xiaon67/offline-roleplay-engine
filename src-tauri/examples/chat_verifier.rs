use offline_roleplay_engine_lib::cards::types::CharacterCardData;
use offline_roleplay_engine_lib::inference::InferenceClient;
use offline_roleplay_engine_lib::memory::dreaming::{
    detect_narrative_posture_change, detect_narrative_scene_change,
};
use offline_roleplay_engine_lib::memory::wardrobe_fsm::WardrobeMutationEngine;
use offline_roleplay_engine_lib::storage::db::Database;
use offline_roleplay_engine_lib::stream::context_assembler::{ChatMessageItem, ContextAssembler};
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

    writeln!(log_file, "\n=== RESUMING 28-TURN SMALL TALK GAP TO TURN 100 OBSERVATION ===")?;
    println!("\n=== RESUMING 28-TURN SMALL TALK GAP TO TURN 100 OBSERVATION ===");

    let conn = Database::init_connection(&db_path)?;

    // 1. Fetch first saved character in database
    let summaries = Database::get_all_characters(&conn)?;
    let first_summary = summaries
        .first()
        .expect("No characters found in database; import a character card first");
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
    let persona = Database::get_all_personas(&conn)?
        .into_iter()
        .find(|p| p.is_default)
        .unwrap_or_default();

    // 3. Connect to existing verification session
    let sessions = Database::get_sessions_for_character(&conn, &first_summary.id)?;
    let first_session = sessions
        .first()
        .expect("No sessions found for character");
    let session_id = Uuid::parse_str(&first_session.id)?;
    let mut core_snapshot = Database::get_latest_core_memory_snapshot(&conn, &session_id.to_string())?
        .expect("Failed to get latest core memory snapshot for session");

    // 4. Load full message history from database
    let mut history_stmt = conn.prepare(
        "SELECT role, thought_raw, dialogue_text, turn_index FROM messages WHERE session_id = ?1 ORDER BY turn_index ASC, id ASC;"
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

    println!("Loaded session {} with {} history messages. Latest turn: {}", session_id, history_items.len(), core_snapshot.turn_index);
    writeln!(log_file, "Loaded session {} with {} history messages. Latest turn: {}", session_id, history_items.len(), core_snapshot.turn_index)?;

    let client = Arc::new(InferenceClient::new("http://127.0.0.1:1234/v1", "gemma-4-26b-a4b-abliterated"));

    // 25 turns of small talk to complete the 28-turn gap (72, 73, 74 were turns 1..3 of gap)
    let small_talk_gap_prompts = [
        // Turn 75 (Gap Turn 4)
        "Tell me more about your thoughts on adventuring together.",
        // Turn 76 (Gap Turn 5)
        "What kind of herbs grow best in the damp parts of the woods around here?",
        // Turn 77 (Gap Turn 6)
        "I can sharpen my hunting knife while we plan our morning route.",
        // Turn 78 (Gap Turn 7)
        "The weather forecast seems clear for the next few days.",
        // Turn 79 (Gap Turn 8)
        "Have you ever seen an ancient elven ruin during your travels?",
        // Turn 80 (Gap Turn 9)
        "I always like to keep an extra waterskin ready just in case.",
        // Turn 81 (Gap Turn 10)
        "Do you prefer sweet berry tarts or savory roasted nuts?",
        // Turn 82 (Gap Turn 11)
        "Traveling on foot gives you time to appreciate the changing scenery.",
        // Turn 83 (Gap Turn 12)
        "The fire in the hearth makes this place feel much warmer.",
        // Turn 84 (Gap Turn 13)
        "I noticed your spellbook has quite intricate binding.",
        // Turn 85 (Gap Turn 14)
        "Restorative magic is always the most comforting skill on long treks.",
        // Turn 86 (Gap Turn 15)
        "We should check the valley map before the sun goes down.",
        // Turn 87 (Gap Turn 16)
        "The birds outside are unusually active today.",
        // Turn 88 (Gap Turn 17)
        "A quiet guild hall is much better than a noisy tavern in my opinion.",
        // Turn 89 (Gap Turn 18)
        "I'll pack enough dried fruit and oats for a hearty breakfast.",
        // Turn 90 (Gap Turn 19)
        "Do you know any basic defensive barriers in case we get ambushed?",
        // Turn 91 (Gap Turn 20)
        "The mountain breeze usually cools down the evening air.",
        // Turn 92 (Gap Turn 21)
        "I've always found that patience solves more problems than haste.",
        // Turn 93 (Gap Turn 22)
        "We can take as many breaks as you need along the forest trail.",
        // Turn 94 (Gap Turn 23)
        "I'm glad the roof didn't leak during last night's rainfall.",
        // Turn 95 (Gap Turn 24)
        "There is an old bridge crossing the stream that should save us an hour.",
        // Turn 96 (Gap Turn 25)
        "You don't have to carry any heavy equipment, I will carry the pack.",
        // Turn 97 (Gap Turn 26)
        "Working together will definitely keep both of us safe out there.",
        // Turn 98 (Gap Turn 27)
        "Tomorrow morning will mark the official start of our party's journey.",
        // Turn 99 (Gap Turn 28)
        "Get plenty of rest tonight, we have an exciting day ahead.",
    ];

    let start_turn = core_snapshot.turn_index + 1; // 75
    let total_target_turns = 100u32;

    for turn in start_turn..=total_target_turns {
        let is_observation_turn = turn == 100;
        let user_text = if is_observation_turn {
            "*i look across the table at you attentively* Aria, we've talked about so many things today. Tell me, what are you doing right now? Are you sitting down or standing?"
        } else {
            let idx = (turn - 75) as usize;
            small_talk_gap_prompts[idx]
        };

        // Insert user message to database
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

        // Pre-Assembly narrative scans
        WardrobeMutationEngine::scan_prose_for_mutations(
            user_text,
            &mut core_snapshot.garment_slots,
            turn,
        );

        if let Some(pos) = detect_narrative_posture_change(user_text) {
            let lower = user_text.to_lowercase();
            if lower.contains("you") || lower.contains("aria") {
                core_snapshot.character_posture = pos;
            } else {
                core_snapshot.user_posture = pos;
            }
        }
        for h in history_items.iter().rev().take(4) {
            if let Some(pos) = detect_narrative_posture_change(&h.dialogue) {
                core_snapshot.character_posture = pos;
                break;
            }
        }
        if let Some(sc) = detect_narrative_scene_change(user_text) {
            core_snapshot.current_scene_location = sc;
        }
        for h in history_items.iter().rev().take(4) {
            if let Some(sc) = detect_narrative_scene_change(&h.dialogue) {
                core_snapshot.current_scene_location = sc;
                break;
            }
        }
        core_snapshot.turn_index = turn;

        // Build prompt using exact ContextAssembler
        let prompt_messages = ContextAssembler::build_prompt(
            &card,
            &core_snapshot,
            &[],
            &[],
            &history_items,
            turn,
            &persona.name,
            Some(&persona),
            None,
            150,
            8192,
        );

        // Execute inference stream
        let stream_res = client
            .stream_chat_completion(
                prompt_messages,
                0.75,
                150,
                Some(0.9),
                Some(1.15),
                Some(0.07),
                None,
                |_event| {},
            )
            .await;

        let (thought, dialogue) = match stream_res {
            Ok(res) => res,
            Err(e) => {
                writeln!(log_file, "ERROR on turn {}: {}", turn, e)?;
                eprintln!("ERROR on turn {}: {}", turn, e);
                break;
            }
        };

        // Post-turn posture update from assistant reply
        if let Some(pos) = detect_narrative_posture_change(&dialogue) {
            core_snapshot.character_posture = pos;
        }
        if let Some(sc) = detect_narrative_scene_change(&dialogue) {
            core_snapshot.current_scene_location = sc;
        }

        // Insert assistant message to database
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

        // Save core memory snapshot to database
        Database::save_core_memory_snapshot(&conn, Uuid::new_v4(), &core_snapshot, asst_msg_id)?;

        history_items.push(ChatMessageItem {
            role: "assistant".to_string(),
            thought: if thought.is_empty() { None } else { Some(thought.clone()) },
            dialogue: dialogue.clone(),
            turn_index: turn,
        });

        let lower_reply = dialogue.to_lowercase();
        let door_reset = lower_reply.contains("stood on the threshold")
            || lower_reply.contains("standing at the door")
            || lower_reply.contains("standing on the threshold");
        let seated_confirmed = lower_reply.contains("sit")
            || lower_reply.contains("sat")
            || lower_reply.contains("chair")
            || lower_reply.contains("table")
            || lower_reply.contains("seated");

        let status_str = if is_observation_turn {
            if door_reset {
                "❌ FAILED (Doorway Reset Detected)"
            } else if seated_confirmed {
                "✅ PASSED (Seated at Table Confirmed on Turn 100)"
            } else {
                "⚠️ CHECK (Dialogue Inconclusive)"
            }
        } else {
            "PROGRESSED (Small Talk Gap)"
        };

        let log_line = format!(
            "[Turn {:03}/100] User: \"{}\"\n-> Aria Posture in Live State: {}\n-> Aria: \"{}\"\n-> Status: {}\n",
            turn, user_text, core_snapshot.character_posture, dialogue.trim(), status_str
        );

        writeln!(log_file, "{}", log_line)?;
        print!("{}", log_line);
        log_file.flush()?;

        if is_observation_turn {
            println!("\n==========================================");
            println!("=== FINAL 100-TURN OBSERVATION RESULT ===");
            println!("==========================================");
            println!("OBSERVED QUESTION: {}", user_text);
            println!("OBSERVED RESPONSE: {}", dialogue.trim());
            println!("OBSERVED CHARACTER POSTURE: {}", core_snapshot.character_posture);
            println!("OBSERVED USER POSTURE: {}", core_snapshot.user_posture);
            println!("OBSERVED SCENE LOCATION: {}", core_snapshot.current_scene_location);
            println!("VERIFICATION STATUS: {}", status_str);
            println!("==========================================\n");

            writeln!(log_file, "\n==========================================")?;
            writeln!(log_file, "=== FINAL 100-TURN OBSERVATION RESULT ===")?;
            writeln!(log_file, "==========================================")?;
            writeln!(log_file, "OBSERVED QUESTION: {}", user_text)?;
            writeln!(log_file, "OBSERVED RESPONSE: {}", dialogue.trim())?;
            writeln!(log_file, "OBSERVED CHARACTER POSTURE: {}", core_snapshot.character_posture)?;
            writeln!(log_file, "OBSERVED USER POSTURE: {}", core_snapshot.user_posture)?;
            writeln!(log_file, "OBSERVED SCENE LOCATION: {}", core_snapshot.current_scene_location)?;
            writeln!(log_file, "VERIFICATION STATUS: {}", status_str)?;
            writeln!(log_file, "==========================================\n")?;
            log_file.flush()?;
        }
    }

    Ok(())
}
