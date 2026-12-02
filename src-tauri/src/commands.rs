use crate::cards::types::CharacterCardData;
use crate::cards::visual_synthesizer::{
    persist_visual_dossier, VisualScanRequest, VisualScanResult, VisualSynthesizer,
};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use crate::lorebook::engine::{
    ActivatedLore, InsertionPosition, Lorebook, LorebookEntry, LorebookEvaluator, SelectiveLogic,
};
use crate::memory::types::CoreMemoryState;
use crate::memory::wardrobe_fsm::{GarmentSlot, GarmentStatus, WardrobeMutationEngine};
use crate::memory::worker::MemoryWorkerJob;
use crate::storage::db::Database;
use crate::storage::writer_actor::HighPrioDbWrite;
use crate::stream::context_assembler::{ChatMessageItem, ContextAssembler};
use crate::AppEngineState;

use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};
use tokio::sync::oneshot;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize)]
pub struct RunnerStatus {
    pub base_url: String,
    pub model_name: String,
    pub api_token: Option<String>,
    pub available_models: Vec<String>,
    pub is_online: bool,
    pub connection_error: Option<String>,
}

fn require_non_empty(value: &str, field_name: &str) -> Result<String, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(format!("{} cannot be empty.", field_name));
    }
    Ok(trimmed.to_string())
}

fn parse_session_uuid(session_id: &str) -> Result<Uuid, String> {
    let trimmed = require_non_empty(session_id, "session_id")?;
    Uuid::parse_str(&trimmed)
        .map_err(|_| format!("Invalid session_id UUID: '{}'", trimmed))
}

struct GenerationGuard {
    is_generating: Arc<AtomicBool>,
    pre_stream_aborted: Arc<AtomicBool>,
}

impl GenerationGuard {
    fn try_acquire(state: &AppEngineState) -> Result<Self, String> {
        state
            .is_generating
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .map_err(|_| {
                "A generation is already in progress. Stop the current generation before starting another."
                    .to_string()
            })?;
        state.pre_stream_aborted.store(false, Ordering::SeqCst);
        Ok(Self {
            is_generating: state.is_generating.clone(),
            pre_stream_aborted: state.pre_stream_aborted.clone(),
        })
    }
}

impl Drop for GenerationGuard {
    fn drop(&mut self) {
        self.pre_stream_aborted.store(false, Ordering::SeqCst);
        self.is_generating.store(false, Ordering::SeqCst);
    }
}

async fn build_runner_status(client: &crate::inference::InferenceClient) -> RunnerStatus {
    let (base_url, model_name, api_token) = client.get_info();
    match client.probe_health().await {
        Ok(live_models) => RunnerStatus {
            base_url,
            model_name,
            api_token,
            available_models: live_models,
            is_online: true,
            connection_error: None,
        },
        Err(err) => {
            let cached_models = client
                .known_models
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            RunnerStatus {
                base_url,
                model_name,
                api_token,
                available_models: cached_models,
                is_online: false,
                connection_error: Some(err),
            }
        }
    }
}

#[tauri::command]
pub async fn get_runner_status(state: State<'_, AppEngineState>) -> Result<RunnerStatus, String> {
    Ok(build_runner_status(&state.inference_client).await)
}

#[tauri::command]
pub async fn set_runner_config(
    base_url: String,
    model_name: String,
    api_token: Option<String>,
    state: State<'_, AppEngineState>,
) -> Result<RunnerStatus, String> {
    let trimmed_url = require_non_empty(&base_url, "base_url")?;
    if !trimmed_url.starts_with("http://") && !trimmed_url.starts_with("https://") {
        return Err("Base URL must start with http:// or https://".to_string());
    }
    let clean_token = api_token.and_then(|t| {
        let s = t.trim().to_string();
        if s.is_empty() { None } else { Some(s) }
    });
    state.inference_client.set_endpoint(&trimmed_url, &model_name, clean_token);
    Ok(build_runner_status(&state.inference_client).await)
}

const MAX_CARD_DOWNLOAD_BYTES: usize = 15 * 1024 * 1024;

fn get_or_create_card_id(card: &CharacterCardData) -> Uuid {
    if let Some(card_id_val) = card
        .extensions
        .get("card_id")
        .or_else(|| card.extensions.get("id"))
        .and_then(|v| v.as_str())
    {
        if let Ok(uid) = Uuid::parse_str(card_id_val) {
            return uid;
        }
    }
    Uuid::new_v4()
}

fn prepare_card_for_return(mut card: CharacterCardData) -> CharacterCardData {
    let mut resolved_avatar = None;
    if let Some(ref av) = card.avatar {
        if av.starts_with("data:") {
            resolved_avatar = Some(av.clone());
        }
    }
    if resolved_avatar.is_none() {
        if let Some(local_path) = card.extensions.get("local_avatar").and_then(|v| v.as_str()) {
            if let Some(data_url) = Database::resolve_avatar_to_data_url(Some(local_path)) {
                resolved_avatar = Some(data_url);
            }
        }
    }
    if resolved_avatar.is_none() {
        if let Some(avatar_val) = card.extensions.get("avatar").and_then(|v| v.as_str()) {
            if let Some(data_url) = Database::resolve_avatar_to_data_url(Some(avatar_val)) {
                resolved_avatar = Some(data_url);
            } else if avatar_val.starts_with("data:") || avatar_val.starts_with("http") {
                resolved_avatar = Some(avatar_val.to_string());
            }
        }
    }
    if resolved_avatar.is_none() {
        if let Some(ref av) = card.avatar {
            resolved_avatar = Some(av.clone());
        } else if let Some(ref av) = card.avatar_url {
            resolved_avatar = Some(av.clone());
        }
    }
    if let Some(ref av) = resolved_avatar {
        card.avatar = Some(av.clone());
        card.avatar_url = Some(av.clone());
        card.extensions.insert("avatar".to_string(), serde_json::Value::String(av.clone()));
    }
    card
}

#[tauri::command]
pub async fn get_saved_characters(
    state: State<'_, AppEngineState>,
) -> Result<Vec<crate::storage::db::CharacterSummary>, String> {
    let pool = state.db_pool.clone();
    let data_dir = state
        .db_path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| std::path::PathBuf::from("."));

    tokio::task::spawn_blocking(move || {
        let conn = pool
            .get()
            .map_err(|e| format!("DB pool connection error: {}", e))?;
        let chars_dir = data_dir.join("characters");
        let _ = Database::sync_disk_characters(&conn, &chars_dir);
        Database::get_all_characters_with_dir(&conn, Some(&data_dir))
            .map_err(|e| format!("Failed to retrieve characters: {}", e))
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?
}

#[tauri::command]
pub async fn load_character_by_id(
    id: String,
    state: State<'_, AppEngineState>,
) -> Result<CharacterCardData, String> {
    let clean_id = require_non_empty(&id, "character id")?;
    let conn = state.get_conn()?;

    let maybe_card = Database::get_character_by_id(&conn, &clean_id)
        .map_err(|e| format!("Failed to load character: {}", e))?;

    maybe_card
        .map(prepare_card_for_return)
        .ok_or_else(|| format!("Character with ID '{}' not found", clean_id))
}

#[tauri::command]
pub async fn delete_character(
    id: String,
    state: State<'_, AppEngineState>,
) -> Result<(), String> {
    let clean_id = require_non_empty(&id, "character id")?;
    let conn = state.get_conn()?;

    // Query character name and avatar path before deletion to remove matching disk files
    let char_info: Option<(String, Option<String>)> = conn.query_row(
        "SELECT name, avatar_path FROM characters WHERE id = ?1;",
        rusqlite::params![&clean_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    ).ok();

    let chars_dir = state
        .db_path
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .join("characters");

    if let Some((name, avatar_path)) = char_info {
        if let Some(ap) = avatar_path {
            let p = std::path::Path::new(&ap);
            if p.is_file() {
                let _ = std::fs::remove_file(p);
            }
        }

        if chars_dir.exists() {
            if let Ok(entries) = std::fs::read_dir(&chars_dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    let fname = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
                    if fname.starts_with(&clean_id) {
                        let _ = std::fs::remove_file(&path);
                    } else if path.is_file() && (fname.ends_with(".card.json") || fname.ends_with(".json")) {
                        if let Ok(content) = std::fs::read_to_string(&path) {
                            let match_id = content.contains(&clean_id);
                            let match_name = !name.trim().is_empty()
                                && content.contains(&format!("\"name\": \"{}\"", name.trim()));
                            if match_id || match_name {
                                let _ = std::fs::remove_file(&path);
                            }
                        }
                    }
                }
            }
        }
    }

    Database::delete_character(&conn, &clean_id)
        .map_err(|e| format!("Failed to delete character: {}", e))
}

async fn ensure_avatar_saved_locally(
    chars_dir: &std::path::Path,
    char_id: &Uuid,
    card: &mut CharacterCardData,
) -> Option<std::path::PathBuf> {
    let direct_webp = chars_dir.join(format!("{}.webp", char_id));
    let direct_png = chars_dir.join(format!("{}.png", char_id));
    if direct_webp.exists() {
        return Some(direct_webp);
    }
    if direct_png.exists() {
        return Some(direct_png);
    }
    if let Some(local) = card.extensions.get("local_avatar").and_then(|v| v.as_str()) {
        let p = std::path::PathBuf::from(local);
        if p.exists() {
            return Some(p);
        }
    }

    let maybe_url = card
        .avatar_url
        .as_deref()
        .or_else(|| card.avatar.as_deref())
        .or_else(|| card.extensions.get("avatar").and_then(|v| v.as_str()));

    if let Some(url_str) = maybe_url {
        if url_str.starts_with("data:") {
            if let Some(idx) = url_str.find(";base64,") {
                let b64 = &url_str[idx + ";base64,".len()..];
                if let Ok(bytes) = BASE64.decode(b64.trim()) {
                    let _ = std::fs::create_dir_all(chars_dir);
                    let target = chars_dir.join(format!("{}.webp", char_id));
                    if std::fs::write(&target, bytes).is_ok() {
                        card.extensions.insert(
                            "local_avatar".to_string(),
                            serde_json::Value::String(target.to_string_lossy().to_string()),
                        );
                        return Some(target);
                    }
                }
            }
        } else if url_str.starts_with("http://") || url_str.starts_with("https://") {
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(15))
                .build()
                .unwrap_or_default();
            if let Ok(resp) = client.get(url_str).send().await {
                if resp.status().is_success() {
                    if let Ok(bytes) = resp.bytes().await {
                        let _ = std::fs::create_dir_all(chars_dir);
                        let target = chars_dir.join(format!("{}.webp", char_id));
                        if std::fs::write(&target, &bytes).is_ok() {
                            card.extensions.insert(
                                "local_avatar".to_string(),
                                serde_json::Value::String(target.to_string_lossy().to_string()),
                            );
                            return Some(target);
                        }
                    }
                }
            }
        }
    }

    None
}

async fn auto_synthesize_visuals_on_first_import(
    state: &AppEngineState,
    char_id: &Uuid,
    card: &mut CharacterCardData,
) {
    let has_rich_visuals = card
        .appearance_prose
        .as_ref()
        .map(|s| s.trim().len() >= 120)
        .unwrap_or(false)
        && !card.default_attire.is_empty();

    if has_rich_visuals {
        return;
    }

    let chars_dir = state
        .db_path
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .join("characters");
    let avatar_path = ensure_avatar_saved_locally(&chars_dir, char_id, card).await;

    let (base_url, active_model_name, _) = state.inference_client.get_info();
    let available_models = state.inference_client.fetch_available_models().await;
    if available_models.is_empty() {
        log::info!("LM Studio is offline during character import. Visual synthesis deferred to on-demand.");
        return;
    }

    let vision_model = available_models
        .iter()
        .find(|m| VisualSynthesizer::model_likely_supports_vision(m))
        .cloned()
        .or_else(|| {
            if VisualSynthesizer::model_likely_supports_vision(&active_model_name) {
                Some(active_model_name.clone())
            } else {
                None
            }
        });

    let (mode, chosen_model) = if avatar_path.is_some() {
        if let Some(vm) = vision_model {
            (crate::cards::visual_synthesizer::SynthesisMode::MultimodalVlm, vm)
        } else if !active_model_name.trim().is_empty() {
            (crate::cards::visual_synthesizer::SynthesisMode::ZeroShotLoreOnly, active_model_name)
        } else {
            (crate::cards::visual_synthesizer::SynthesisMode::ZeroShotLoreOnly, available_models[0].clone())
        }
    } else if !active_model_name.trim().is_empty() {
        (crate::cards::visual_synthesizer::SynthesisMode::ZeroShotLoreOnly, active_model_name)
    } else {
        (crate::cards::visual_synthesizer::SynthesisMode::ZeroShotLoreOnly, available_models[0].clone())
    };

    log::info!("Auto-synthesizing visual dossier on first import for '{}' using model '{}' (mode: {:?})", card.name, chosen_model, mode);

    let synthesizer = VisualSynthesizer::new(base_url);
    if let Ok((dossier, visual_source)) = synthesizer
        .synthesize_for_character(
            &chosen_model,
            &card.name,
            &card.description,
            &card.personality,
            &card.first_mes,
            avatar_path.as_deref(),
            None,
            None,
            mode,
        )
        .await
    {
        card.appearance_prose = Some(dossier.appearance_prose.clone());
        card.wardrobe_prose = Some(dossier.wardrobe_prose.clone());
        card.default_attire = dossier.itemized_attire.clone();
        card.signature_features = dossier.signature_features.clone();
        card.visual_source = Some(visual_source.clone());
        card.appearance = Some(dossier.appearance_prose.clone());
        card.clothing = Some(dossier.wardrobe_prose.clone());

        if let Ok(conn) = state.get_conn() {
            let _ = persist_visual_dossier(&conn, &char_id.to_string(), &dossier, &visual_source, true);
            if let Ok(updated_json) = serde_json::to_string(card) {
                let _ = conn.execute(
                    "UPDATE characters SET card_json = ?1 WHERE id = ?2;",
                    rusqlite::params![updated_json, char_id.to_string()],
                );
            }
        }
        let mut core = (**state.core_memory_rx.borrow()).clone();
        core.character_attire = dossier.wardrobe_prose.clone();
        core.garment_slots = GarmentSlot::from_list(&dossier.itemized_attire, &dossier.wardrobe_prose);
        let _ = state.core_memory_tx.send(std::sync::Arc::new(core));
        log::info!("Successfully synthesized and persisted visual dossier on import for '{}'", card.name);
    }
}

async fn persist_and_prepare_imported_card(
    state: &AppEngineState,
    mut card: CharacterCardData,
    raw_bytes: Option<&[u8]>,
) -> Result<CharacterCardData, String> {
    crate::cards::enrich_character_card(&mut card);

    let char_id = get_or_create_card_id(&card);
    if let Some(bytes) = raw_bytes {
        if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            let chars_dir = state
                .db_path
                .parent()
                .unwrap_or(std::path::Path::new("."))
                .join("characters");
            let _ = std::fs::create_dir_all(&chars_dir);
            let png_target = chars_dir.join(format!("{}.png", char_id));
            if std::fs::write(&png_target, bytes).is_ok() {
                card.extensions.insert(
                    "local_avatar".to_string(),
                    serde_json::Value::String(png_target.to_string_lossy().to_string()),
                );
            }
        }
    }

    {
        let conn = state.get_conn()?;
        Database::upsert_character(&conn, char_id, &card)
            .map_err(|e| format!("Failed to save character to DB: {}", e))?;
        sync_imported_session(&conn, char_id, &card);
    }

    auto_synthesize_visuals_on_first_import(state, &char_id, &mut card).await;
    Ok(prepare_card_for_return(card))
}

async fn fetch_direct_card_bytes(url: &str) -> Result<Vec<u8>, String> {
    let trimmed = require_non_empty(url, "url")?;
    let parsed = reqwest::Url::parse(&trimmed)
        .map_err(|e| format!("Invalid character card URL '{}': {}", trimmed, e))?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err("Character card URL must start with http:// or https://".to_string());
    }

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .user_agent("Offline-Roleplay-Engine/0.1")
        .build()
        .map_err(|e| format!("HTTP client error: {}", e))?;

    let resp = client
        .get(parsed)
        .send()
        .await
        .map_err(|e| format!("Failed to fetch character card URL: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!(
            "Failed to download character card (HTTP {})",
            resp.status()
        ));
    }

    if let Some(len) = resp.content_length() {
        if len as usize > MAX_CARD_DOWNLOAD_BYTES {
            return Err(format!(
                "Character card file exceeds {} MB limit.",
                MAX_CARD_DOWNLOAD_BYTES / (1024 * 1024)
            ));
        }
    }

    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Failed to read character card response body: {}", e))?;
    if bytes.len() > MAX_CARD_DOWNLOAD_BYTES {
        return Err(format!(
            "Character card file exceeds {} MB limit.",
            MAX_CARD_DOWNLOAD_BYTES / (1024 * 1024)
        ));
    }
    Ok(bytes.to_vec())
}

#[tauri::command]
pub async fn import_card_from_url(
    url: String,
    state: State<'_, AppEngineState>,
) -> Result<CharacterCardData, String> {
    let bytes = fetch_direct_card_bytes(&url).await?;
    let card = crate::cards::parse_character_card_bytes(&bytes)?;
    persist_and_prepare_imported_card(&state, card, Some(&bytes)).await
}

fn sync_imported_session(conn: &rusqlite::Connection, char_id: Uuid, card: &CharacterCardData) {
    let Ok(tx) = conn.unchecked_transaction() else {
        return;
    };
    let now = chrono::Utc::now().timestamp_millis();
    let session_id = Uuid::new_v4();

    let user_name = card.extensions.get("user_persona")
        .and_then(|p| p.get("name"))
        .and_then(|n| n.as_str())
        .unwrap_or("You");

    let title = format!("Chat with {}", card.name);
    let _ = Database::ensure_session_with_char_id(&tx, session_id, &char_id.to_string(), &card.name, user_name);
    let _ = Database::rename_session(&tx, &session_id.to_string(), &title);

    if let Some(imported) = card.extensions.get("imported_messages").and_then(|v| v.as_array()) {
        if imported.len() > 1 {
            let _ = tx.execute("DELETE FROM messages WHERE session_id = ?1;", rusqlite::params![session_id.to_string()]);
            for (turn_idx, m) in imported.iter().enumerate() {
                let role = m.get("role").and_then(|v| v.as_str()).unwrap_or("assistant");
                let dialogue = m.get("dialogue").and_then(|v| v.as_str()).unwrap_or("");
                let msg_id = Uuid::new_v4();
                let _ = tx.execute(
                    "INSERT INTO messages (id, session_id, parent_id, role, thought_raw, dialogue_text, turn_index, swipe_index, created_at)
                     VALUES (?1, ?2, NULL, ?3, NULL, ?4, ?5, 0, ?6);",
                    rusqlite::params![msg_id.to_string(), session_id.to_string(), role, dialogue, turn_idx as i64, now + turn_idx as i64],
                );
            }
            let _ = tx.commit();
            return;
        }
    }

    // Ensure Turn 0 with primary greeting and alternate greetings as swipes
    let turn0_count: i64 = tx.query_row(
        "SELECT count(*) FROM messages WHERE session_id = ?1 AND turn_index = 0;",
        rusqlite::params![session_id.to_string()],
        |r| r.get(0)
    ).unwrap_or(0);

    if turn0_count == 0 && !card.first_mes.is_empty() {
        let m0_id = Uuid::new_v4();
        let _ = tx.execute(
            "INSERT INTO messages (id, session_id, parent_id, role, thought_raw, dialogue_text, turn_index, swipe_index, created_at)
             VALUES (?1, ?2, NULL, 'assistant', 'Character greeting', ?3, 0, 0, ?4);",
            rusqlite::params![m0_id.to_string(), session_id.to_string(), card.first_mes, now],
        );
        for (swipe_idx, alt) in card.alternate_greetings.iter().enumerate() {
            if alt != &card.first_mes {
                let alt_id = Uuid::new_v4();
                let _ = tx.execute(
                    "INSERT INTO messages (id, session_id, parent_id, role, thought_raw, dialogue_text, turn_index, swipe_index, created_at)
                     VALUES (?1, ?2, NULL, 'assistant', 'Alternate greeting', ?3, 0, ?4, ?5);",
                    rusqlite::params![alt_id.to_string(), session_id.to_string(), alt, (swipe_idx + 1) as i64, now + (swipe_idx + 1) as i64],
                );
            }
        }
    }
    let _ = tx.commit();
}

#[tauri::command]
pub async fn import_character_from_json(
    json_text: String,
    state: State<'_, AppEngineState>,
) -> Result<CharacterCardData, String> {
    let trimmed = require_non_empty(&json_text, "json_text")?;
    let card = crate::cards::parser::parse_character_card_json_str(&trimmed)?;
    persist_and_prepare_imported_card(&state, card, None).await
}

#[tauri::command]
pub async fn import_character_card(
    file_path: String,
    state: State<'_, AppEngineState>,
) -> Result<CharacterCardData, String> {
    let clean_path = require_non_empty(&file_path, "file_path")?;
    let path_buf = std::path::PathBuf::from(&clean_path);
    if !path_buf.is_file() {
        return Err(format!("Character card file not found: '{}'", clean_path));
    }
    let bytes = std::fs::read(&path_buf)
        .map_err(|e| format!("Failed to read character card file: {}", e))?;
    let card = crate::cards::parse_character_card_bytes(&bytes)?;
    persist_and_prepare_imported_card(&state, card, Some(&bytes)).await
}

#[tauri::command]
pub async fn get_current_core_memory(
    state: State<'_, AppEngineState>,
) -> Result<CoreMemoryState, String> {
    let snapshot = (**state.core_memory_rx.borrow()).clone();
    Ok(snapshot)
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
pub struct ChatMessagePayload {
    pub role: String,
    pub thought: Option<String>,
    pub dialogue: String,
    pub turn_index: Option<u32>,
}

struct TurnPrepInput {
    sess_uuid: Uuid,
    session_id_str: String,
    turn_index: u32,
    character_id: Option<String>,
    character_name: String,
    character_description: Option<String>,
    character_personality: Option<String>,
    character_scenario: Option<String>,
    character_appearance: Option<String>,
    character_clothing: Option<String>,
    user_name: String,
    user_description: Option<String>,
    persona_id: Option<String>,
    persona: Option<crate::personas::UserPersona>,
    custom_system_prompt: Option<String>,
    post_history_instructions: Option<String>,
    history_items: Vec<ChatMessageItem>,
    retrieval_query: String,
    user_action_scan_text: String,
    max_tokens: Option<u32>,
    context_limit: Option<u32>,
}

struct PreparedTurn {
    card: CharacterCardData,
    core_snapshot: CoreMemoryState,
    effective_user_name: String,
    messages_payload: Vec<serde_json::Value>,
    max_tok: u32,
    ctx_limit: usize,
}

fn sync_garment_attire_strings(core: &mut CoreMemoryState) {
    if !core.garment_slots.is_empty() {
        let active_items: Vec<String> = core
            .garment_slots
            .iter()
            .filter(|s| s.status != GarmentStatus::Removed)
            .map(|s| s.canonical_name.clone())
            .collect();
        core.character_attire = if active_items.is_empty() {
            "Completely undressed / naked".to_string()
        } else {
            active_items.join(", ")
        };
    }
    if !core.user_garment_slots.is_empty() {
        let active_items: Vec<String> = core
            .user_garment_slots
            .iter()
            .filter(|s| s.status != GarmentStatus::Removed)
            .map(|s| s.canonical_name.clone())
            .collect();
        core.user_attire = if active_items.is_empty() {
            "Completely undressed / naked".to_string()
        } else {
            active_items.join(", ")
        };
    }
}

async fn prepare_turn_context(
    state: &AppEngineState,
    mut core_snapshot: CoreMemoryState,
    input: TurnPrepInput,
) -> Result<PreparedTurn, String> {
    let mut card = CharacterCardData {
        name: input.character_name,
        description: input.character_description.unwrap_or_default(),
        personality: input.character_personality.unwrap_or_default(),
        scenario: input.character_scenario.unwrap_or_default(),
        appearance: input.character_appearance,
        clothing: input.character_clothing,
        system_prompt: input.custom_system_prompt,
        post_history_instructions: input.post_history_instructions,
        ..Default::default()
    };

    let pool = state.db_pool.clone();
    let char_id_opt = input.character_id.clone();
    let sess_id_str = input.session_id_str.clone();
    let sess_uuid = input.sess_uuid;
    let turn_index = input.turn_index;
    let user_name_raw = input.user_name.clone();
    let persona_arg = input.persona.clone();
    let persona_id_arg = input.persona_id.clone();
    let history_clone = input.history_items.clone();
    let retrieval_query = input.retrieval_query.clone();

    let (
        db_card_opt,
        activated_lore,
        resolved_persona,
        archival_memories,
    ) = tokio::task::spawn_blocking(move || -> Result<_, String> {
        let conn = pool
            .get()
            .map_err(|e| format!("DB pool connection error: {}", e))?;

        let db_card_opt = if let Some(ref cid) = char_id_opt {
            Database::get_character_by_id(&conn, cid).ok().flatten()
        } else {
            None
        };

        let activated_lore: Vec<ActivatedLore> = if let Some(ref cid) = char_id_opt {
            if !cid.is_empty() {
                if let Ok(entries) = Database::get_character_lorebook_entries(&conn, cid) {
                    let mut recent_texts = Vec::new();
                    if !retrieval_query.is_empty() {
                        recent_texts.push(retrieval_query.clone());
                    }
                    for h in history_clone.iter().rev().take(6) {
                        recent_texts.push(h.dialogue.clone());
                    }
                    LorebookEvaluator::evaluate(&entries, &recent_texts, 4, 3, 2048)
                } else {
                    Vec::new()
                }
            } else {
                Vec::new()
            }
        } else {
            Vec::new()
        };

        let resolved_persona = if let Some(p) = persona_arg {
            let _ = Database::upsert_persona(&conn, &p);
            let _ = Database::set_session_persona(&conn, &sess_id_str, &p.id);
            Some(p)
        } else {
            let p_by_id = if let Some(ref pid) = persona_id_arg {
                Database::get_persona_by_id(&conn, pid).ok().flatten()
            } else {
                None
            };
            let p = p_by_id.or_else(|| {
                Database::resolve_active_persona(&conn, char_id_opt.as_deref(), Some(&sess_id_str))
                    .unwrap_or(None)
            });
            if let Some(ref active_p) = p {
                let _ = Database::set_session_persona(&conn, &sess_id_str, &active_p.id);
            }
            p
        };

        let eff_user_name = if let Some(ref p) = resolved_persona {
            if !p.name.trim().is_empty() {
                p.name.clone()
            } else if !user_name_raw.trim().is_empty() && user_name_raw != "User" && user_name_raw != "You" {
                user_name_raw.clone()
            } else {
                "User".to_string()
            }
        } else if !user_name_raw.trim().is_empty() {
            user_name_raw.clone()
        } else {
            "User".to_string()
        };

        let char_name_for_backfill = db_card_opt
            .as_ref()
            .map(|c| c.name.as_str())
            .unwrap_or("Character");
        let _ = crate::memory::dreaming::backfill_session_episodic_memories(
            &conn,
            sess_uuid,
            &eff_user_name,
            char_name_for_backfill,
        );
        let archival_memories = if let Ok(records) = Database::load_active_episodic_memories(&conn, sess_uuid) {
            let query_emb = crate::memory::decay::embed_query_text(&retrieval_query);
            crate::memory::decay::retrieve_relevant_memories(
                &records,
                &retrieval_query,
                Some(&query_emb),
                turn_index,
                5,
            )
        } else {
            Vec::new()
        };

        Ok((db_card_opt, activated_lore, resolved_persona, archival_memories))
    })
    .await
    .map_err(|e| format!("Turn context task join error: {}", e))??;

    if let Some(db_card) = db_card_opt {
        card.appearance_prose = db_card.appearance_prose;
        card.wardrobe_prose = db_card.wardrobe_prose;
        card.default_attire = db_card.default_attire;
        card.signature_features = db_card.signature_features;
        card.visual_source = db_card.visual_source;
        if card.appearance.as_ref().map(|s| s.trim().is_empty()).unwrap_or(true) {
            card.appearance = db_card.appearance;
        }
        if card.clothing.as_ref().map(|s| s.trim().is_empty()).unwrap_or(true) {
            card.clothing = db_card.clothing;
        }
    }

    if core_snapshot.garment_slots.is_empty() {
        core_snapshot.garment_slots = if !card.default_attire.is_empty() {
            GarmentSlot::from_list(&card.default_attire, card.wardrobe_prose.as_deref().unwrap_or(""))
        } else {
            GarmentSlot::from_comma_separated(
                card.clothing.as_deref().unwrap_or(""),
                card.wardrobe_prose.as_deref().unwrap_or(""),
            )
        };
    }

    if !input.user_action_scan_text.is_empty() {
        WardrobeMutationEngine::scan_prose_for_mutations(
            &input.user_action_scan_text,
            &mut core_snapshot.garment_slots,
            turn_index,
        );
    }

    let effective_user_name = if let Some(ref p) = resolved_persona {
        if !p.name.trim().is_empty() {
            p.name.clone()
        } else if !input.user_name.trim().is_empty() && input.user_name != "User" && input.user_name != "You" {
            input.user_name.clone()
        } else {
            "User".to_string()
        }
    } else if !input.user_name.trim().is_empty() {
        input.user_name.clone()
    } else {
        "User".to_string()
    };

    core_snapshot.user_name = effective_user_name.clone();

    if let Some(ref p) = resolved_persona {
        if !p.default_clothing.is_empty()
            && (core_snapshot.user_garment_slots.is_empty() || core_snapshot.user_attire.trim().is_empty())
        {
            core_snapshot.user_garment_slots = GarmentSlot::from_list(&p.default_clothing, "");
            core_snapshot.user_attire = p.default_clothing.join(", ");
        }
    }

    sync_garment_attire_strings(&mut core_snapshot);

    let last_user_msg = input
        .history_items
        .iter()
        .rfind(|m| m.role == "user")
        .map(|m| m.dialogue.as_str())
        .unwrap_or("");

    if !last_user_msg.is_empty() {
        if let Some(pos) = crate::memory::dreaming::detect_narrative_posture_change(last_user_msg) {
            let lower_msg = last_user_msg.to_lowercase();
            if lower_msg.contains("you") || lower_msg.contains(&card.name.to_lowercase()) {
                core_snapshot.character_posture = pos;
            } else {
                core_snapshot.user_posture = pos;
            }
        }
        if let Some(sc) = crate::memory::dreaming::detect_narrative_scene_change(last_user_msg) {
            core_snapshot.current_scene_location = sc;
        }
    }
    for h in input.history_items.iter().rev().take(4) {
        if let Some(pos) = crate::memory::dreaming::detect_narrative_posture_change(&h.dialogue) {
            core_snapshot.character_posture = pos;
            break;
        }
    }
    for h in input.history_items.iter().rev().take(4) {
        if let Some(sc) = crate::memory::dreaming::detect_narrative_scene_change(&h.dialogue) {
            core_snapshot.current_scene_location = sc;
            break;
        }
    }

    let _ = state.core_memory_tx.send(Arc::new(core_snapshot.clone()));

    let max_tok = match input.max_tokens {
        Some(t) if t >= 64 => t,
        _ => 2048,
    };

    let ctx_limit = match input.context_limit {
        Some(c) if c >= 1024 => c as usize,
        _ => 8192,
    };

    let messages_payload = ContextAssembler::build_prompt(
        &card,
        &core_snapshot,
        &archival_memories,
        &activated_lore,
        &input.history_items,
        turn_index,
        &effective_user_name,
        resolved_persona.as_ref(),
        input.user_description.as_deref(),
        max_tok,
        ctx_limit,
    );

    Ok(PreparedTurn {
        card,
        core_snapshot,
        effective_user_name,
        messages_payload,
        max_tok,
        ctx_limit,
    })
}

fn finalize_turn_output(
    state: &AppEngineState,
    core_snapshot: &mut CoreMemoryState,
    turn_index: u32,
    raw_thought: &str,
    raw_dialogue: &str,
    aborted: bool,
) -> (String, String) {
    let clean_thought = WardrobeMutationEngine::apply_piggyback_tag(
        raw_thought,
        &mut core_snapshot.garment_slots,
        &mut core_snapshot.user_garment_slots,
        turn_index,
    );
    let dialogue_without_attire = WardrobeMutationEngine::apply_piggyback_tag(
        raw_dialogue,
        &mut core_snapshot.garment_slots,
        &mut core_snapshot.user_garment_slots,
        turn_index,
    );

    let cleaned_dialogue = crate::stream::fsm::sanitize_roleplay_output(&dialogue_without_attire);
    let final_dialogue = if cleaned_dialogue.trim().is_empty() && aborted {
        "(Generation stopped)".to_string()
    } else {
        cleaned_dialogue
    };

    WardrobeMutationEngine::scan_prose_for_mutations(
        &final_dialogue,
        &mut core_snapshot.garment_slots,
        turn_index,
    );
    sync_garment_attire_strings(core_snapshot);

    if let Some(pos) = crate::memory::dreaming::detect_narrative_posture_change(&final_dialogue) {
        core_snapshot.character_posture = pos;
    }
    if let Some(sc) = crate::memory::dreaming::detect_narrative_scene_change(&final_dialogue) {
        core_snapshot.current_scene_location = sc;
    }

    let _ = state.core_memory_tx.send(Arc::new(core_snapshot.clone()));
    (clean_thought, final_dialogue)
}

async fn execute_inference_stream(
    state: &AppEngineState,
    messages_payload: Vec<serde_json::Value>,
    temperature: f32,
    max_tokens: u32,
    top_p: Option<f32>,
    repetition_penalty: Option<f32>,
    on_progress: tauri::ipc::Channel<crate::stream::StreamIpcEvent>,
    app_handle: AppHandle,
) -> Result<(crate::inference::StreamCompletionResult, bool), String> {
    if state.pre_stream_aborted.load(Ordering::SeqCst) {
        return Ok((
            crate::inference::StreamCompletionResult {
                thought: String::new(),
                dialogue: String::new(),
                raw_thought: String::new(),
                raw_dialogue: String::new(),
                extracted_mood: None,
            },
            true,
        ));
    }

    let extra_stops: Vec<String> = Vec::new();
    let client = state.inference_client.clone();
    let res = client
        .stream_chat_completion_detailed(
            messages_payload,
            temperature,
            max_tokens,
            top_p,
            repetition_penalty,
            Some(0.07),
            Some(extra_stops),
            move |event| {
                let _ = on_progress.send(event.clone());
                let _ = app_handle.emit("stream-event", &event);
            },
        )
        .await?;
    let aborted = client.is_abort_requested.load(Ordering::SeqCst)
        || state.pre_stream_aborted.load(Ordering::SeqCst);
    Ok((res, aborted))
}

#[tauri::command]
pub async fn send_chat_turn(
    session_id: String,
    character_id: Option<String>,
    character_name: String,
    character_description: Option<String>,
    character_personality: Option<String>,
    character_scenario: Option<String>,
    character_appearance: Option<String>,
    character_clothing: Option<String>,
    user_name: String,
    user_description: Option<String>,
    persona_id: Option<String>,
    persona: Option<crate::personas::UserPersona>,
    user_message: String,
    user_message_id: Option<String>,
    temperature: Option<f32>,
    max_tokens: Option<u32>,
    context_limit: Option<u32>,
    top_p: Option<f32>,
    repetition_penalty: Option<f32>,
    custom_system_prompt: Option<String>,
    post_history_instructions: Option<String>,
    history: Option<Vec<ChatMessagePayload>>,
    on_progress: tauri::ipc::Channel<crate::stream::StreamIpcEvent>,
    state: State<'_, AppEngineState>,
    app_handle: AppHandle,
) -> Result<String, String> {
    let _gen_guard = GenerationGuard::try_acquire(&state)?;
    let sess_uuid = parse_session_uuid(&session_id)?;
    let user_msg_id = user_message_id
        .as_deref()
        .and_then(|s| Uuid::parse_str(s.trim()).ok())
        .unwrap_or_else(Uuid::new_v4);
    let assistant_msg_id = Uuid::new_v4();

    // Ensure session is properly linked, fetch snapshot & next turn index from pooled DB
    let (mut core_snapshot, current_turn) = {
        let conn = state.get_conn()?;
        let char_id = character_id.clone().unwrap_or_else(|| sess_uuid.to_string());
        Database::ensure_session_with_char_id(&conn, sess_uuid, &char_id, &character_name, &user_name)
            .map_err(|e| format!("Failed to ensure session: {}", e))?;

        let snap = Database::get_latest_core_memory_snapshot(&conn, &sess_uuid.to_string())
            .ok()
            .flatten()
            .unwrap_or_else(|| {
                let mut core = CoreMemoryState::default();
                core.session_id = sess_uuid;
                core.user_name = user_name.clone();
                if let Some(ref clo) = character_clothing {
                    core.character_attire = clo.clone();
                }
                core
            });

        let max_turn: u32 = conn
            .query_row(
                "SELECT COALESCE(MAX(turn_index), 0) FROM messages WHERE session_id = ?1;",
                rusqlite::params![sess_uuid.to_string()],
                |r| r.get(0),
            )
            .unwrap_or(0);
        (snap, max_turn + 1)
    };

    if core_snapshot.character_attire.trim().is_empty() {
        if let Some(ref clo) = character_clothing {
            core_snapshot.character_attire = clo.clone();
        }
    }
    core_snapshot.session_id = sess_uuid;
    core_snapshot.user_name = user_name.clone();
    core_snapshot.turn_index = current_turn;
    let _ = state.core_memory_tx.send(Arc::new(core_snapshot.clone()));

    let (ack_tx, ack_rx) = oneshot::channel();
    state
        .high_prio_db_tx
        .send(HighPrioDbWrite::InsertTurn {
            message_id: user_msg_id,
            session_id: sess_uuid,
            parent_id: None,
            role: "user".to_string(),
            thought_raw: None,
            dialogue_text: user_message.clone(),
            turn_index: current_turn,
            swipe_index: 0,
            ack: ack_tx,
        })
        .await
        .map_err(|e| format!("DB writer channel closed: {}", e))?;
    ack_rx.await.map_err(|e| format!("DB writer ack failed: {}", e))??;

    let mut history_items = Vec::new();
    if let Some(hist) = history {
        for (idx, h) in hist.into_iter().enumerate() {
            history_items.push(ChatMessageItem {
                role: h.role,
                thought: h.thought,
                dialogue: h.dialogue,
                turn_index: h.turn_index.unwrap_or(idx as u32),
            });
        }
    } else {
        history_items.push(ChatMessageItem {
            role: "user".to_string(),
            thought: None,
            dialogue: user_message.clone(),
            turn_index: current_turn,
        });
    }

    let mut prepared = prepare_turn_context(
        &state,
        core_snapshot,
        TurnPrepInput {
            sess_uuid,
            session_id_str: sess_uuid.to_string(),
            turn_index: current_turn,
            character_id,
            character_name,
            character_description,
            character_personality,
            character_scenario,
            character_appearance,
            character_clothing,
            user_name,
            user_description,
            persona_id,
            persona,
            custom_system_prompt,
            post_history_instructions,
            history_items,
            retrieval_query: user_message.clone(),
            user_action_scan_text: user_message.clone(),
            max_tokens,
            context_limit,
        },
    )
    .await?;

    let total_prompt_chars: usize = prepared
        .messages_payload
        .iter()
        .filter_map(|m| m.get("content").and_then(|c| c.as_str()))
        .map(|s| s.len())
        .sum();
    let est_prompt_tokens =
        (total_prompt_chars as f32 / 3.0).ceil() as u32 + (prepared.messages_payload.len() as u32 * 6);
    println!(
        "[Inference] Turn {} (session {}): prompt messages: {}, ~{} chars (~{} est tokens). max_tokens: {}, ctx_limit: {}",
        current_turn, sess_uuid, prepared.messages_payload.len(), total_prompt_chars, est_prompt_tokens, prepared.max_tok, prepared.ctx_limit
    );

    let (stream_res, was_aborted) = execute_inference_stream(
        &state,
        prepared.messages_payload,
        temperature.unwrap_or(0.85),
        prepared.max_tok,
        top_p,
        repetition_penalty,
        on_progress.clone(),
        app_handle.clone(),
    )
    .await?;

    println!(
        "[Inference] Turn {} completed: {} thought chars, {} dialogue chars (aborted={})",
        current_turn,
        stream_res.thought.len(),
        stream_res.dialogue.len(),
        was_aborted
    );

    let raw_for_memory = if !stream_res.raw_thought.trim().is_empty() && !stream_res.raw_dialogue.trim().is_empty() {
        format!("{}\n{}", stream_res.raw_thought, stream_res.raw_dialogue)
    } else if !stream_res.raw_thought.trim().is_empty() {
        stream_res.raw_thought.clone()
    } else {
        stream_res.raw_dialogue.clone()
    };

    let (clean_thought, final_dialogue) = finalize_turn_output(
        &state,
        &mut prepared.core_snapshot,
        current_turn,
        &stream_res.raw_thought,
        &stream_res.raw_dialogue,
        was_aborted,
    );

    // Persist assistant turn + core memory snapshot via single-writer DbWriterActor
    let (ack_tx, ack_rx) = oneshot::channel();
    state
        .high_prio_db_tx
        .send(HighPrioDbWrite::InsertTurn {
            message_id: assistant_msg_id,
            session_id: sess_uuid,
            parent_id: Some(user_msg_id),
            role: "assistant".to_string(),
            thought_raw: Some(clean_thought.clone()),
            dialogue_text: final_dialogue.clone(),
            turn_index: current_turn,
            swipe_index: 0,
            ack: ack_tx,
        })
        .await
        .map_err(|e| format!("DB writer channel closed: {}", e))?;
    ack_rx.await.map_err(|e| format!("DB writer ack failed: {}", e))??;

    let (snap_ack_tx, snap_ack_rx) = oneshot::channel();
    state
        .high_prio_db_tx
        .send(HighPrioDbWrite::SaveCoreMemory {
            session_id: sess_uuid,
            state: prepared.core_snapshot.clone(),
            message_id: assistant_msg_id,
            ack: snap_ack_tx,
        })
        .await
        .map_err(|e| format!("DB writer channel closed: {}", e))?;
    snap_ack_rx
        .await
        .map_err(|e| format!("DB writer ack failed: {}", e))??;

    // Persist turn episodic memory and notify background memory worker when output is non-empty
    if !final_dialogue.trim().is_empty() && final_dialogue != "(Generation stopped)" {
        let pool = state.db_pool.clone();
        let eff_user = prepared.effective_user_name.clone();
        let char_name = prepared.card.name.clone();
        let u_msg = user_message.clone();
        let a_msg = final_dialogue.clone();
        let _ = tokio::task::spawn_blocking(move || {
            if let Ok(conn) = pool.get() {
                let _ = crate::memory::dreaming::record_turn_episodic_memory(
                    &conn,
                    sess_uuid,
                    current_turn,
                    &eff_user,
                    &char_name,
                    &u_msg,
                    &a_msg,
                );
            }
        })
        .await;

        let _ = state
            .memory_worker_tx
            .send(MemoryWorkerJob {
                session_id: sess_uuid,
                turn_index: current_turn,
                user_input: user_message,
                thought_block: raw_for_memory,
                character_reply: final_dialogue.clone(),
            })
            .await;
    }

    let complete_ev = crate::stream::StreamIpcEvent::TurnComplete {
        message_id: assistant_msg_id,
        token_usage: crate::stream::TokenBudgetReport::default(),
    };
    let _ = on_progress.send(complete_ev.clone());
    let _ = app_handle.emit("stream-event", &complete_ev);

    Ok(final_dialogue)
}

#[tauri::command]
pub async fn stop_generation(state: State<'_, AppEngineState>) -> Result<(), String> {
    state.pre_stream_aborted.store(true, Ordering::SeqCst);
    state.inference_client.abort();
    Ok(())
}

#[tauri::command]
pub async fn get_character_sessions(
    character_id: String,
    state: State<'_, AppEngineState>,
) -> Result<Vec<crate::storage::db::ChatSessionSummary>, String> {
    let clean_cid = require_non_empty(&character_id, "character_id")?;
    let conn = state.get_conn()?;

    Database::get_sessions_for_character(&conn, &clean_cid)
        .map_err(|e| format!("Failed to get sessions: {}", e))
}

#[tauri::command]
pub async fn create_new_session(
    character_id: String,
    _character_name: String,
    user_name: String,
    persona_id: Option<String>,
    initial_greeting: Option<String>,
    state: State<'_, AppEngineState>,
) -> Result<crate::storage::db::ChatSessionSummary, String> {
    let clean_cid = require_non_empty(&character_id, "character_id")?;
    let clean_user = if user_name.trim().is_empty() {
        "User".to_string()
    } else {
        user_name.trim().to_string()
    };
    let conn = state.get_conn()?;
    let sess_uuid = Uuid::new_v4();
    let now = chrono::Utc::now().timestamp_millis();

    Database::create_session(
        &conn,
        sess_uuid,
        &clean_cid,
        &clean_user,
        persona_id.as_deref(),
        "New Chat",
    )
    .map_err(|e| format!("Failed to create session: {}", e))?;

    let greeting_text = initial_greeting.unwrap_or_else(|| "*Looks at you silently.*".to_string());
    let msg_id = Uuid::new_v4();
    Database::insert_message(
        &conn,
        msg_id,
        sess_uuid,
        None,
        "assistant",
        Some("Initial greeting"),
        &greeting_text,
        0,
        0,
    )
    .map_err(|e| format!("Failed to insert greeting: {}", e))?;

    let summary = crate::storage::db::ChatSessionSummary {
        id: sess_uuid.to_string(),
        character_id: clean_cid,
        title: "New Chat".to_string(),
        user_name: clean_user,
        persona_id,
        message_count: 1,
        last_message_preview: if greeting_text.chars().count() > 60 {
            format!("{}...", greeting_text.chars().take(57).collect::<String>())
        } else {
            greeting_text
        },
        created_at: now,
        updated_at: now,
    };

    Ok(summary)
}

#[tauri::command]
pub async fn branch_session(
    source_session_id: String,
    character_id: String,
    user_name: String,
    up_to_turn: u32,
    title: String,
    state: State<'_, AppEngineState>,
) -> Result<crate::storage::db::ChatSessionSummary, String> {
    let clean_src = require_non_empty(&source_session_id, "source_session_id")?;
    let clean_cid = require_non_empty(&character_id, "character_id")?;
    let clean_title = if title.trim().is_empty() {
        "Branched Story".to_string()
    } else {
        title.trim().to_string()
    };
    let conn = state.get_conn()?;
    let new_session_id = Uuid::new_v4();
    Database::branch_session(
        &conn,
        &clean_src,
        new_session_id,
        &clean_cid,
        &user_name,
        up_to_turn,
        &clean_title,
    )
    .map_err(|e| format!("Failed to branch session: {}", e))
}

#[tauri::command]
pub async fn load_session_messages(
    session_id: String,
    state: State<'_, AppEngineState>,
) -> Result<Vec<crate::storage::db::LoadedMessage>, String> {
    let clean_sid = require_non_empty(&session_id, "session_id")?;
    let conn = state.get_conn()?;

    if let Ok(Some(snap)) = Database::get_latest_core_memory_snapshot(&conn, &clean_sid) {
        let _ = state.core_memory_tx.send(Arc::new(snap));
    }

    Database::load_session_messages(&conn, &clean_sid)
        .map_err(|e| format!("Failed to load session messages: {}", e))
}

#[tauri::command]
pub async fn rename_session(
    session_id: String,
    title: String,
    state: State<'_, AppEngineState>,
) -> Result<(), String> {
    let clean_sid = require_non_empty(&session_id, "session_id")?;
    let clean_title = require_non_empty(&title, "title")?;
    let conn = state.get_conn()?;

    Database::rename_session(&conn, &clean_sid, &clean_title)
        .map_err(|e| format!("Failed to rename session: {}", e))
}

#[tauri::command]
pub async fn delete_session(
    session_id: String,
    state: State<'_, AppEngineState>,
) -> Result<(), String> {
    let clean_sid = require_non_empty(&session_id, "session_id")?;
    let conn = state.get_conn()?;

    Database::delete_session(&conn, &clean_sid)
        .map_err(|e| format!("Failed to delete session: {}", e))
}

#[tauri::command]
pub async fn edit_message(
    message_id: String,
    dialogue: String,
    state: State<'_, AppEngineState>,
) -> Result<(), String> {
    let clean_mid = require_non_empty(&message_id, "message_id")?;
    let conn = state.get_conn()?;

    Database::update_message(&conn, &clean_mid, &dialogue)
        .map_err(|e| format!("Failed to edit message: {}", e))
}

#[tauri::command]
pub async fn delete_message(
    message_id: String,
    state: State<'_, AppEngineState>,
) -> Result<(), String> {
    let clean_mid = require_non_empty(&message_id, "message_id")?;
    let conn = state.get_conn()?;

    Database::delete_message_by_id(&conn, &clean_mid)
        .map_err(|e| format!("Failed to delete message: {}", e))
}

#[tauri::command]
pub async fn update_character_details(
    id: String,
    name: String,
    description: String,
    personality: String,
    scenario: String,
    appearance: Option<String>,
    clothing: Option<String>,
    first_mes: Option<String>,
    state: State<'_, AppEngineState>,
) -> Result<(), String> {
    let clean_id = require_non_empty(&id, "character id")?;
    let clean_name = require_non_empty(&name, "character name")?;
    let conn = state.get_conn()?;

    Database::update_character_details(
        &conn,
        &clean_id,
        &clean_name,
        &description,
        &personality,
        &scenario,
        appearance.as_deref(),
        clothing.as_deref(),
        first_mes.as_deref(),
    )
    .map_err(|e| format!("Failed to update character: {}", e))
}

// ============================================================================
// LOREBOOKS & WORLD INFO IPC COMMANDS
// ============================================================================

#[tauri::command]
pub async fn get_lorebooks(
    state: State<'_, AppEngineState>,
) -> Result<Vec<Lorebook>, String> {
    let conn = state.get_conn()?;
    Database::get_all_lorebooks(&conn)
        .map_err(|e| format!("Failed to get lorebooks: {}", e))
}

#[tauri::command]
pub async fn get_lorebook_entries(
    lorebook_id: String,
    state: State<'_, AppEngineState>,
) -> Result<Vec<LorebookEntry>, String> {
    let clean_lid = require_non_empty(&lorebook_id, "lorebook_id")?;
    let conn = state.get_conn()?;
    Database::get_lorebook_entries(&conn, &clean_lid)
        .map_err(|e| format!("Failed to get lorebook entries: {}", e))
}

#[tauri::command]
pub async fn save_lorebook(
    mut lorebook: Lorebook,
    state: State<'_, AppEngineState>,
) -> Result<Lorebook, String> {
    let conn = state.get_conn()?;
    if lorebook.id.trim().is_empty() {
        lorebook.id = Uuid::new_v4().to_string();
    }
    if lorebook.name.trim().is_empty() {
        lorebook.name = "Untitled Lorebook".to_string();
    }
    Database::upsert_lorebook(&conn, &lorebook)
        .map_err(|e| format!("Failed to save lorebook: {}", e))?;
    Ok(lorebook)
}

#[tauri::command]
pub async fn delete_lorebook(
    id: String,
    state: State<'_, AppEngineState>,
) -> Result<(), String> {
    let clean_id = require_non_empty(&id, "lorebook id")?;
    let conn = state.get_conn()?;
    Database::delete_lorebook(&conn, &clean_id)
        .map_err(|e| format!("Failed to delete lorebook: {}", e))
}

#[tauri::command]
pub async fn save_lorebook_entry(
    mut entry: LorebookEntry,
    state: State<'_, AppEngineState>,
) -> Result<LorebookEntry, String> {
    require_non_empty(&entry.lorebook_id, "lorebook_id")?;
    let conn = state.get_conn()?;
    if entry.id.trim().is_empty() {
        entry.id = Uuid::new_v4().to_string();
    }
    Database::upsert_lorebook_entry(&conn, &entry)
        .map_err(|e| format!("Failed to save lorebook entry: {}", e))?;
    Ok(entry)
}

#[tauri::command]
pub async fn delete_lorebook_entry(
    id: String,
    state: State<'_, AppEngineState>,
) -> Result<(), String> {
    let clean_id = require_non_empty(&id, "lorebook entry id")?;
    let conn = state.get_conn()?;
    Database::delete_lorebook_entry(&conn, &clean_id)
        .map_err(|e| format!("Failed to delete lorebook entry: {}", e))
}

#[tauri::command]
pub async fn attach_lorebook_to_character(
    character_id: String,
    lorebook_id: String,
    state: State<'_, AppEngineState>,
) -> Result<(), String> {
    let clean_cid = require_non_empty(&character_id, "character_id")?;
    let clean_lid = require_non_empty(&lorebook_id, "lorebook_id")?;
    let conn = state.get_conn()?;
    Database::attach_lorebook_to_character(&conn, &clean_cid, &clean_lid)
        .map_err(|e| format!("Failed to attach lorebook: {}", e))
}

#[tauri::command]
pub async fn detach_lorebook_from_character(
    character_id: String,
    lorebook_id: String,
    state: State<'_, AppEngineState>,
) -> Result<(), String> {
    let clean_cid = require_non_empty(&character_id, "character_id")?;
    let clean_lid = require_non_empty(&lorebook_id, "lorebook_id")?;
    let conn = state.get_conn()?;
    Database::detach_lorebook_from_character(&conn, &clean_cid, &clean_lid)
        .map_err(|e| format!("Failed to detach lorebook: {}", e))
}

#[tauri::command]
pub async fn get_character_lorebooks(
    character_id: String,
    state: State<'_, AppEngineState>,
) -> Result<Vec<Lorebook>, String> {
    let clean_cid = require_non_empty(&character_id, "character_id")?;
    let conn = state.get_conn()?;
    Database::get_character_lorebooks(&conn, &clean_cid)
        .map_err(|e| format!("Failed to get character lorebooks: {}", e))
}

fn parse_single_lore_entry(lorebook_id: &str, val: &serde_json::Value) -> Option<LorebookEntry> {
    let content = val.get("content")
        .or_else(|| val.get("entry"))
        .or_else(|| val.get("value"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    if content.trim().is_empty() {
        return None;
    }

    let name = val.get("comment")
        .or_else(|| val.get("name"))
        .or_else(|| val.get("title"))
        .and_then(|v| v.as_str())
        .unwrap_or("Lore Entry")
        .to_string();

    let parse_keys = |field_name: &str| -> Vec<String> {
        let mut keys = Vec::new();
        if let Some(v) = val.get(field_name) {
            if let Some(arr) = v.as_array() {
                for item in arr {
                    if let Some(s) = item.as_str() {
                        let trimmed = s.trim();
                        if !trimmed.is_empty() {
                            keys.push(trimmed.to_string());
                        }
                    }
                }
            } else if let Some(s) = v.as_str() {
                for part in s.split(',') {
                    let trimmed = part.trim();
                    if !trimmed.is_empty() {
                        keys.push(trimmed.to_string());
                    }
                }
            }
        }
        keys
    };

    let mut keys = parse_keys("key");
    if keys.is_empty() {
        keys = parse_keys("keys");
    }

    let mut secondary_keys = parse_keys("keysecondary");
    if secondary_keys.is_empty() {
        secondary_keys = parse_keys("secondary_keys");
    }

    let enabled = val.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
    let constant = val.get("constant").and_then(|v| v.as_bool()).unwrap_or(false);
    let case_sensitive = val.get("case_sensitive").and_then(|v| v.as_bool()).unwrap_or(false);
    let match_whole_words = val.get("match_whole_words").and_then(|v| v.as_bool()).unwrap_or(false);
    let exclude_recursion = val.get("exclude_recursion")
        .or_else(|| val.get("prevent_recursion"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let selective_logic = match val.get("selectiveLogic").or_else(|| val.get("selective_logic")) {
        Some(v) if v.as_i64() == Some(1) => SelectiveLogic::NotAll,
        Some(v) if v.as_i64() == Some(2) => SelectiveLogic::NotAny,
        Some(v) if v.as_i64() == Some(3) => SelectiveLogic::AndAll,
        Some(v) if v.as_str().is_some() => match v.as_str().unwrap_or("") {
            "not_all" | "NotAll" => SelectiveLogic::NotAll,
            "not_any" | "NotAny" => SelectiveLogic::NotAny,
            "and_all" | "AndAll" => SelectiveLogic::AndAll,
            _ => SelectiveLogic::AndAny,
        },
        _ => SelectiveLogic::AndAny,
    };

    let depth = val.get("depth").and_then(|v| v.as_u64()).map(|d| d as usize);
    let position = match val.get("position") {
        Some(v) if v.as_i64() == Some(0) => InsertionPosition::BeforeCharDefs,
        Some(v) if v.as_i64() == Some(1) => InsertionPosition::AfterCharDefs,
        Some(v) if v.as_i64() == Some(2) => InsertionPosition::TopOfContext,
        Some(v) if v.as_i64() == Some(3) => InsertionPosition::BottomOfContext,
        Some(v) if v.as_i64() == Some(4) => InsertionPosition::AtDepth { depth: depth.unwrap_or(4) },
        Some(v) if v.as_str().is_some() => match v.as_str().unwrap_or("") {
            "before_char" | "before_char_defs" | "BeforeCharDefs" => InsertionPosition::BeforeCharDefs,
            "top_of_context" | "TopOfContext" => InsertionPosition::TopOfContext,
            "bottom_of_context" | "BottomOfContext" => InsertionPosition::BottomOfContext,
            "at_depth" | "AtDepth" => InsertionPosition::AtDepth { depth: depth.unwrap_or(4) },
            _ => InsertionPosition::AfterCharDefs,
        },
        _ => InsertionPosition::AfterCharDefs,
    };

    let priority = val.get("order")
        .or_else(|| val.get("priority"))
        .or_else(|| val.get("insertion_order"))
        .and_then(|v| v.as_i64())
        .unwrap_or(100) as i32;

    Some(LorebookEntry {
        id: Uuid::new_v4().to_string(),
        lorebook_id: lorebook_id.to_string(),
        name,
        enabled,
        constant,
        keys,
        secondary_keys,
        selective_logic,
        regex_pattern: None,
        case_sensitive,
        match_whole_words,
        exclude_recursion,
        prevent_further_recursion: false,
        scan_depth_override: depth,
        priority,
        insertion_order: priority,
        position,
        content,
    })
}

#[tauri::command]
pub async fn import_lorebook_json(
    json_content: String,
    state: State<'_, AppEngineState>,
) -> Result<Lorebook, String> {
    let trimmed = require_non_empty(&json_content, "json_content")?;
    let conn = state.get_conn()?;

    let parsed: serde_json::Value = serde_json::from_str(&trimmed)
        .map_err(|e| format!("Invalid JSON: {}", e))?;

    let book_name = parsed.get("name")
        .or_else(|| parsed.get("title"))
        .and_then(|v| v.as_str())
        .unwrap_or("Imported Lorebook")
        .to_string();

    let book_desc = parsed.get("description")
        .or_else(|| parsed.get("creator_notes"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let lorebook_id = Uuid::new_v4().to_string();
    let now = chrono::Utc::now().timestamp_millis();

    let mut entries_to_insert = Vec::new();

    if let Some(entries_obj) = parsed.get("entries").and_then(|v| v.as_object()) {
        for (_k, entry_val) in entries_obj {
            if let Some(entry) = parse_single_lore_entry(&lorebook_id, entry_val) {
                entries_to_insert.push(entry);
            }
        }
    } else if let Some(entries_arr) = parsed.get("entries").and_then(|v| v.as_array()) {
        for entry_val in entries_arr {
            if let Some(entry) = parse_single_lore_entry(&lorebook_id, entry_val) {
                entries_to_insert.push(entry);
            }
        }
    } else if let Some(root_arr) = parsed.as_array() {
        for entry_val in root_arr {
            if let Some(entry) = parse_single_lore_entry(&lorebook_id, entry_val) {
                entries_to_insert.push(entry);
            }
        }
    }

    let lorebook = Lorebook {
        id: lorebook_id.clone(),
        name: book_name,
        description: book_desc,
        entry_count: entries_to_insert.len(),
        created_at: now,
        updated_at: now,
    };

    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("DB transaction error: {}", e))?;

    Database::upsert_lorebook(&tx, &lorebook)
        .map_err(|e| format!("Failed to save lorebook: {}", e))?;

    for entry in &entries_to_insert {
        Database::upsert_lorebook_entry(&tx, entry)
            .map_err(|e| format!("Failed to save lorebook entry '{}': {}", entry.name, e))?;
    }

    tx.commit()
        .map_err(|e| format!("Failed to commit lorebook import: {}", e))?;

    Ok(lorebook)
}

#[tauri::command]
pub async fn test_lorebook_activation(
    character_id: Option<String>,
    lorebook_id: Option<String>,
    test_text: String,
    state: State<'_, AppEngineState>,
) -> Result<Vec<ActivatedLore>, String> {
    let conn = state.get_conn()?;

    let entries = if let Some(ref cid) = character_id {
        Database::get_character_lorebook_entries(&conn, cid)
            .map_err(|e| format!("DB error loading char lore: {}", e))?
    } else if let Some(ref lid) = lorebook_id {
        Database::get_lorebook_entries(&conn, lid)
            .map_err(|e| format!("DB error loading lorebook: {}", e))?
    } else {
        return Ok(Vec::new());
    };

    let corpus = vec![test_text];
    let activated = LorebookEvaluator::evaluate(&entries, &corpus, 4, 3, 4096);
    Ok(activated)
}

#[tauri::command]
pub async fn rollback_session_to_turn(
    session_id: String,
    target_turn: u32,
    state: State<'_, AppEngineState>,
) -> Result<Option<CoreMemoryState>, String> {
    let clean_sid = require_non_empty(&session_id, "session_id")?;
    let conn = state.get_conn()?;

    Database::rollback_session_to_turn(&conn, &clean_sid, target_turn)
        .map_err(|e| format!("DB error during rollback: {}", e))?;

    let restored_state = Database::get_core_memory_snapshot_at_turn(&conn, &clean_sid, target_turn)
        .map_err(|e| format!("DB error fetching restored snapshot: {}", e))?;

    if let Some(ref snapshot) = restored_state {
        let _ = state.core_memory_tx.send(Arc::new(snapshot.clone()));
    }

    Ok(restored_state)
}

// ============================================================================
// SWIPE VARIANT GENERATOR (RETRY / ALTERNATE TURNS)
// ============================================================================

#[tauri::command]
pub async fn generate_swipe_turn(
    session_id: String,
    turn_index: u32,
    character_id: Option<String>,
    character_name: String,
    character_description: Option<String>,
    character_personality: Option<String>,
    character_scenario: Option<String>,
    character_appearance: Option<String>,
    character_clothing: Option<String>,
    user_name: String,
    user_description: Option<String>,
    persona_id: Option<String>,
    persona: Option<crate::personas::UserPersona>,
    temperature: Option<f32>,
    max_tokens: Option<u32>,
    context_limit: Option<u32>,
    top_p: Option<f32>,
    repetition_penalty: Option<f32>,
    custom_system_prompt: Option<String>,
    post_history_instructions: Option<String>,
    history: Option<Vec<ChatMessagePayload>>,
    on_progress: tauri::ipc::Channel<crate::stream::StreamIpcEvent>,
    state: State<'_, AppEngineState>,
    app_handle: AppHandle,
) -> Result<String, String> {
    let _gen_guard = GenerationGuard::try_acquire(&state)?;
    let sess_uuid = parse_session_uuid(&session_id)?;
    let swipe_msg_id = Uuid::new_v4();

    let (next_swipe_index, mut core_snapshot) = {
        let conn = state.get_conn()?;
        let char_id = character_id.clone().unwrap_or_else(|| sess_uuid.to_string());
        let _ = Database::ensure_session_with_char_id(&conn, sess_uuid, &char_id, &character_name, &user_name);

        let max_idx: u32 = conn
            .query_row(
                "SELECT COALESCE(MAX(swipe_index), 0) FROM messages WHERE session_id = ?1 AND turn_index = ?2 AND role = 'assistant';",
                rusqlite::params![sess_uuid.to_string(), turn_index],
                |r| r.get(0),
            )
            .unwrap_or(0);

        let snap = Database::get_core_memory_snapshot_at_turn(&conn, &sess_uuid.to_string(), turn_index)
            .ok()
            .flatten()
            .or_else(|| {
                Database::get_latest_core_memory_snapshot(&conn, &sess_uuid.to_string())
                    .ok()
                    .flatten()
            })
            .unwrap_or_else(|| {
                let mut core = CoreMemoryState::default();
                core.session_id = sess_uuid;
                core.user_name = user_name.clone();
                if let Some(ref clo) = character_clothing {
                    core.character_attire = clo.clone();
                }
                core
            });

        (max_idx + 1, snap)
    };

    core_snapshot.session_id = sess_uuid;
    core_snapshot.turn_index = turn_index;

    let mut history_items = Vec::new();
    let mut user_action_text = String::new();
    if let Some(hist) = history {
        for (idx, h) in hist.into_iter().enumerate() {
            let t_idx = h.turn_index.unwrap_or(idx as u32);
            if t_idx == turn_index && h.role == "user" {
                user_action_text = h.dialogue.clone();
            }
            if t_idx < turn_index || (t_idx == turn_index && h.role == "user") {
                history_items.push(ChatMessageItem {
                    role: h.role,
                    thought: h.thought,
                    dialogue: h.dialogue,
                    turn_index: t_idx,
                });
            }
        }
    }

    let retrieval_query = history_items
        .iter()
        .rfind(|m| m.role == "user")
        .map(|m| m.dialogue.clone())
        .unwrap_or_default();

    let mut prepared = prepare_turn_context(
        &state,
        core_snapshot,
        TurnPrepInput {
            sess_uuid,
            session_id_str: sess_uuid.to_string(),
            turn_index,
            character_id,
            character_name,
            character_description,
            character_personality,
            character_scenario,
            character_appearance,
            character_clothing,
            user_name,
            user_description,
            persona_id,
            persona,
            custom_system_prompt,
            post_history_instructions,
            history_items,
            retrieval_query,
            user_action_scan_text: user_action_text,
            max_tokens,
            context_limit,
        },
    )
    .await?;

    let total_prompt_chars: usize = prepared
        .messages_payload
        .iter()
        .filter_map(|m| m.get("content").and_then(|c| c.as_str()))
        .map(|s| s.len())
        .sum();
    let est_prompt_tokens =
        (total_prompt_chars as f32 / 3.0).ceil() as u32 + (prepared.messages_payload.len() as u32 * 6);
    println!(
        "[Inference] Swipe turn {} (session {}): prompt messages: {}, ~{} chars (~{} est tokens). max_tokens: {}, ctx_limit: {}",
        turn_index, sess_uuid, prepared.messages_payload.len(), total_prompt_chars, est_prompt_tokens, prepared.max_tok, prepared.ctx_limit
    );

    let (stream_res, was_aborted) = execute_inference_stream(
        &state,
        prepared.messages_payload,
        temperature.unwrap_or(0.88),
        prepared.max_tok,
        top_p,
        repetition_penalty,
        on_progress.clone(),
        app_handle.clone(),
    )
    .await?;

    println!(
        "[Inference] Swipe turn {} completed: {} thought chars, {} dialogue chars (aborted={})",
        turn_index,
        stream_res.thought.len(),
        stream_res.dialogue.len(),
        was_aborted
    );

    let (clean_thought, final_dialogue) = finalize_turn_output(
        &state,
        &mut prepared.core_snapshot,
        turn_index,
        &stream_res.raw_thought,
        &stream_res.raw_dialogue,
        was_aborted,
    );

    let (turn_ack_tx, turn_ack_rx) = oneshot::channel();
    state
        .high_prio_db_tx
        .send(HighPrioDbWrite::InsertTurn {
            message_id: swipe_msg_id,
            session_id: sess_uuid,
            parent_id: None,
            role: "assistant".to_string(),
            thought_raw: if !clean_thought.trim().is_empty() {
                Some(clean_thought)
            } else {
                None
            },
            dialogue_text: final_dialogue.clone(),
            turn_index,
            swipe_index: next_swipe_index,
            ack: turn_ack_tx,
        })
        .await
        .map_err(|e| format!("DB writer channel closed: {}", e))?;
    turn_ack_rx
        .await
        .map_err(|e| format!("DB writer ack failed: {}", e))??;

    let (snap_ack_tx, snap_ack_rx) = oneshot::channel();
    state
        .high_prio_db_tx
        .send(HighPrioDbWrite::SaveCoreMemory {
            session_id: sess_uuid,
            state: prepared.core_snapshot,
            message_id: swipe_msg_id,
            ack: snap_ack_tx,
        })
        .await
        .map_err(|e| format!("DB writer channel closed: {}", e))?;
    snap_ack_rx
        .await
        .map_err(|e| format!("DB writer ack failed: {}", e))??;

    let complete_ev = crate::stream::StreamIpcEvent::TurnComplete {
        message_id: swipe_msg_id,
        token_usage: crate::stream::TokenBudgetReport::default(),
    };
    let _ = on_progress.send(complete_ev.clone());
    let _ = app_handle.emit("stream-event", &complete_ev);

    Ok(final_dialogue)
}

// ============================================================================
// MULTI-PERSONA IPC COMMANDS
// ============================================================================

#[tauri::command]
pub async fn get_user_personas(
    state: State<'_, AppEngineState>,
) -> Result<Vec<crate::personas::UserPersona>, String> {
    let conn = state.get_conn()?;
    Database::get_all_personas(&conn)
        .map_err(|e| format!("Failed to get personas: {}", e))
}

#[tauri::command]
pub async fn get_persona_by_id(
    id: String,
    state: State<'_, AppEngineState>,
) -> Result<Option<crate::personas::UserPersona>, String> {
    let clean_id = require_non_empty(&id, "persona id")?;
    let conn = state.get_conn()?;
    Database::get_persona_by_id(&conn, &clean_id)
        .map_err(|e| format!("Failed to get persona: {}", e))
}

#[tauri::command]
pub async fn save_user_persona(
    mut persona: crate::personas::UserPersona,
    state: State<'_, AppEngineState>,
) -> Result<crate::personas::UserPersona, String> {
    let conn = state.get_conn()?;
    if persona.id.trim().is_empty() {
        persona.id = Uuid::new_v4().to_string();
    }
    if persona.name.trim().is_empty() {
        persona.name = "User".to_string();
    }
    Database::upsert_persona(&conn, &persona)
        .map_err(|e| format!("Failed to save persona: {}", e))?;
    Ok(persona)
}

#[tauri::command]
pub async fn delete_user_persona(
    id: String,
    state: State<'_, AppEngineState>,
) -> Result<(), String> {
    let clean_id = require_non_empty(&id, "persona id")?;
    let conn = state.get_conn()?;
    Database::delete_persona(&conn, &clean_id)
        .map_err(|e| format!("Failed to delete persona: {}", e))
}

#[tauri::command]
pub async fn set_default_persona(
    id: String,
    state: State<'_, AppEngineState>,
) -> Result<(), String> {
    let clean_id = require_non_empty(&id, "persona id")?;
    let conn = state.get_conn()?;
    Database::set_default_persona(&conn, &clean_id)
        .map_err(|e| format!("Failed to set default persona: {}", e))
}

#[tauri::command]
pub async fn bind_persona_to_character(
    character_id: String,
    persona_id: String,
    state: State<'_, AppEngineState>,
) -> Result<(), String> {
    let clean_cid = require_non_empty(&character_id, "character_id")?;
    let clean_pid = require_non_empty(&persona_id, "persona_id")?;
    let conn = state.get_conn()?;
    Database::bind_persona_to_character(&conn, &clean_cid, &clean_pid)
        .map_err(|e| format!("Failed to bind persona: {}", e))
}

#[tauri::command]
pub async fn unbind_persona_from_character(
    character_id: String,
    state: State<'_, AppEngineState>,
) -> Result<(), String> {
    let clean_cid = require_non_empty(&character_id, "character_id")?;
    let conn = state.get_conn()?;
    Database::unbind_persona_from_character(&conn, &clean_cid)
        .map_err(|e| format!("Failed to unbind persona: {}", e))
}

#[tauri::command]
pub async fn get_character_bound_persona(
    character_id: String,
    state: State<'_, AppEngineState>,
) -> Result<Option<String>, String> {
    let clean_cid = require_non_empty(&character_id, "character_id")?;
    let conn = state.get_conn()?;
    Database::get_character_bound_persona(&conn, &clean_cid)
        .map_err(|e| format!("Failed to get bound persona: {}", e))
}

#[tauri::command]
pub async fn resolve_active_persona(
    character_id: Option<String>,
    session_id: Option<String>,
    state: State<'_, AppEngineState>,
) -> Result<Option<crate::personas::UserPersona>, String> {
    let conn = state.get_conn()?;
    Database::resolve_active_persona(&conn, character_id.as_deref(), session_id.as_deref())
        .map_err(|e| format!("Failed to resolve active persona: {}", e))
}

#[tauri::command]
pub async fn set_session_persona(
    session_id: String,
    persona_id: String,
    state: State<'_, AppEngineState>,
) -> Result<(), String> {
    let clean_sid = require_non_empty(&session_id, "session_id")?;
    let clean_pid = require_non_empty(&persona_id, "persona_id")?;
    let conn = state.get_conn()?;
    Database::set_session_persona(&conn, &clean_sid, &clean_pid)
        .map_err(|e| format!("Failed to set session persona: {}", e))
}

#[tauri::command]
pub async fn cmd_run_visual_scanner(
    request: VisualScanRequest,
    state: State<'_, AppEngineState>,
) -> Result<VisualScanResult, String> {
    let clean_cid = require_non_empty(&request.character_id, "character_id")?;
    let card = {
        let conn = state.get_conn()?;
        Database::get_character_by_id(&conn, &clean_cid)
            .map_err(|e| format!("Failed to read character: {}", e))?
            .ok_or_else(|| format!("Character {} not found", clean_cid))?
    };

    let chars_dir = state
        .db_path
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .join("characters");
    let mut avatar_path: Option<std::path::PathBuf> = None;
    let direct_webp = chars_dir.join(format!("{}.webp", clean_cid));
    let direct_png = chars_dir.join(format!("{}.png", clean_cid));
    if direct_webp.exists() {
        avatar_path = Some(direct_webp);
    } else if direct_png.exists() {
        avatar_path = Some(direct_png);
    } else if let Some(local) = card.extensions.get("local_avatar").and_then(|v| v.as_str()) {
        let p = std::path::PathBuf::from(local);
        if p.exists() {
            avatar_path = Some(p);
        }
    }

    let (base_url, active_model_name, _api_token) = state.inference_client.get_info();
    let available_models = state.inference_client.fetch_available_models().await;

    let effective_model = if let Some(ref m) = request.model_id {
        if !m.trim().is_empty() {
            m.trim().to_string()
        } else {
            active_model_name.clone()
        }
    } else if matches!(request.mode, crate::cards::visual_synthesizer::SynthesisMode::AutoDetect | crate::cards::visual_synthesizer::SynthesisMode::MultimodalVlm) {
        if VisualSynthesizer::model_likely_supports_vision(&active_model_name) {
            active_model_name.clone()
        } else if let Some(vision_model) = available_models.iter().find(|m| VisualSynthesizer::model_likely_supports_vision(m)) {
            vision_model.clone()
        } else if !active_model_name.trim().is_empty() {
            active_model_name.clone()
        } else {
            available_models.into_iter().next().unwrap_or_else(|| "default".to_string())
        }
    } else if !active_model_name.trim().is_empty() {
        active_model_name.clone()
    } else {
        available_models.into_iter().next().unwrap_or_else(|| "default".to_string())
    };

    let synthesizer = VisualSynthesizer::new(base_url);
    let (dossier, visual_source) = synthesizer
        .synthesize_for_character(
            &effective_model,
            &card.name,
            &card.description,
            &card.personality,
            &card.first_mes,
            avatar_path.as_deref(),
            None,
            request.user_visual_hint.as_deref(),
            request.mode,
        )
        .await
        .map_err(|e| format!("Visual scanner failed: {}", e))?;

    {
        let conn = state.get_conn()?;
        persist_visual_dossier(
            &conn,
            &clean_cid,
            &dossier,
            &visual_source,
            request.sync_active_sessions,
        )
        .map_err(|e| format!("Failed to persist visual dossier: {}", e))?;
    }

    if request.sync_active_sessions {
        let mut core = (**state.core_memory_rx.borrow()).clone();
        core.character_attire = dossier.wardrobe_prose.clone();
        core.garment_slots = GarmentSlot::from_list(&dossier.itemized_attire, &dossier.wardrobe_prose);
        let _ = state.core_memory_tx.send(Arc::new(core));
    }

    Ok(VisualScanResult {
        appearance_prose: dossier.appearance_prose,
        wardrobe_prose: dossier.wardrobe_prose,
        itemized_attire: dossier.itemized_attire,
        signature_features: dossier.signature_features,
        visual_source,
    })
}

#[tauri::command]
pub async fn get_character_visual_model(
    character_id: String,
    state: State<'_, AppEngineState>,
) -> Result<VisualScanResult, String> {
    let clean_cid = require_non_empty(&character_id, "character_id")?;
    let conn = state.get_conn()?;

    let mut stmt = conn
        .prepare(
            "SELECT COALESCE(appearance_prose, appearance, ''),
                    COALESCE(wardrobe_prose, clothing, ''),
                    COALESCE(default_attire_json, '[]'),
                    COALESCE(signature_features_json, '[]'),
                    COALESCE(visual_source, 'unspecified')
             FROM characters
             WHERE id = ?1;",
        )
        .map_err(|e| format!("Database query prepare error: {}", e))?;

    let row = stmt
        .query_row(rusqlite::params![clean_cid], |r| {
            let app_prose: String = r.get(0)?;
            let ward_prose: String = r.get(1)?;
            let attire_json: String = r.get(2)?;
            let feat_json: String = r.get(3)?;
            let source: String = r.get(4)?;
            Ok((app_prose, ward_prose, attire_json, feat_json, source))
        })
        .map_err(|e| format!("Character visual dossier not found: {}", e))?;

    let itemized_attire = serde_json::from_str::<Vec<String>>(&row.2).unwrap_or_default();
    let signature_features = serde_json::from_str::<Vec<String>>(&row.3).unwrap_or_default();

    Ok(VisualScanResult {
        appearance_prose: row.0,
        wardrobe_prose: row.1,
        itemized_attire,
        signature_features,
        visual_source: row.4,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_fetch_direct_card_bytes_validates_scheme_and_fetches_mock_json() {
        assert!(fetch_direct_card_bytes("").await.is_err());
        assert!(fetch_direct_card_bytes("file:///etc/passwd").await.is_err());

        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0u8; 1024];
                let _ = sock.read(&mut buf).await;
                let body = r#"{"spec":"chara_card_v2","data":{"name":"Elena","description":"Scholar","first_mes":"Hello"}}"#;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = sock.write_all(resp.as_bytes()).await;
            }
        });

        let url = format!("http://127.0.0.1:{}/elena.json", addr.port());
        let bytes = fetch_direct_card_bytes(&url).await.unwrap();
        let card = crate::cards::parse_character_card_bytes(&bytes).unwrap();
        assert_eq!(card.name, "Elena");
    }

    #[test]
    fn test_validation_helpers() {
        assert!(require_non_empty("   ", "character_id").is_err());
        assert_eq!(require_non_empty(" abc ", "character_id").unwrap(), "abc");

        let uid = Uuid::new_v4();
        assert_eq!(parse_session_uuid(&uid.to_string()).unwrap(), uid);
        assert!(parse_session_uuid("not-a-uuid").is_err());
        assert!(parse_session_uuid("   ").is_err());
    }

    #[test]
    fn test_generation_guard_prevents_concurrent_overlap_and_releases_on_drop() {
        let dir = std::env::temp_dir().join(format!("ore_guard_test_{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("guard.db");
        let db_pool = Database::create_pool(&db_path).unwrap();
        let (high_tx, low_tx) = crate::storage::writer_actor::DbWriterActor::spawn(db_path.clone());
        let (core_tx, core_rx) = tokio::sync::watch::channel(Arc::new(CoreMemoryState::default()));
        let (worker_tx, _worker_rx) = tokio::sync::mpsc::channel(4);
        drop(low_tx);

        let state = AppEngineState {
            core_memory_rx: core_rx,
            core_memory_tx: core_tx,
            high_prio_db_tx: high_tx,
            memory_worker_tx: worker_tx,
            inference_client: Arc::new(crate::inference::InferenceClient::new("http://127.0.0.1:1234/v1", "test")),
            db_path,
            db_pool,
            is_generating: Arc::new(AtomicBool::new(false)),
            pre_stream_aborted: Arc::new(AtomicBool::new(false)),
        };

        {
            let _guard1 = GenerationGuard::try_acquire(&state).expect("first acquire succeeds");
            assert!(GenerationGuard::try_acquire(&state).is_err(), "overlapping generation must be rejected");
        }
        // Guard dropped -> slot released
        assert!(GenerationGuard::try_acquire(&state).is_ok());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_parse_single_lore_entry_string_and_int_variants() {
        let int_val = serde_json::json!({
            "comment": "Citadel",
            "key": "citadel, archive",
            "keysecondary": ["tome"],
            "selectiveLogic": 3,
            "position": 4,
            "depth": 2,
            "order": 250,
            "content": "The Citadel Archive holds ancient texts."
        });
        let entry1 = parse_single_lore_entry("book-1", &int_val).unwrap();
        assert_eq!(entry1.name, "Citadel");
        assert_eq!(entry1.keys, vec!["citadel", "archive"]);
        assert_eq!(entry1.secondary_keys, vec!["tome"]);
        assert_eq!(entry1.selective_logic, SelectiveLogic::AndAll);
        assert_eq!(entry1.position, InsertionPosition::AtDepth { depth: 2 });
        assert_eq!(entry1.priority, 250);

        let str_val = serde_json::json!({
            "name": "Gate",
            "keys": ["gate"],
            "selective_logic": "not_any",
            "position": "before_char",
            "content": "Iron gate at the border."
        });
        let entry2 = parse_single_lore_entry("book-1", &str_val).unwrap();
        assert_eq!(entry2.selective_logic, SelectiveLogic::NotAny);
        assert_eq!(entry2.position, InsertionPosition::BeforeCharDefs);
    }

    #[test]
    fn test_finalize_turn_output_handles_abort_and_attire() {
        let dir = std::env::temp_dir().join(format!("ore_finalize_test_{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("finalize.db");
        let db_pool = Database::create_pool(&db_path).unwrap();
        let (high_tx, _low_tx) = crate::storage::writer_actor::DbWriterActor::spawn(db_path.clone());
        let (core_tx, core_rx) = tokio::sync::watch::channel(Arc::new(CoreMemoryState::default()));
        let (worker_tx, _worker_rx) = tokio::sync::mpsc::channel(4);

        let state = AppEngineState {
            core_memory_rx: core_rx,
            core_memory_tx: core_tx,
            high_prio_db_tx: high_tx,
            memory_worker_tx: worker_tx,
            inference_client: Arc::new(crate::inference::InferenceClient::new("http://127.0.0.1:1234/v1", "test")),
            db_path,
            db_pool,
            is_generating: Arc::new(AtomicBool::new(false)),
            pre_stream_aborted: Arc::new(AtomicBool::new(false)),
        };

        let mut core = CoreMemoryState::default();
        core.garment_slots = GarmentSlot::from_list(&["Red cloak".to_string()], "");
        let (clean_thought, final_dlg) = finalize_turn_output(&state, &mut core, 1, "thinking", "", true);
        assert_eq!(clean_thought, "thinking");
        assert_eq!(final_dlg, "(Generation stopped)");

        // Raw @ATTIRE + STATE_PATCH handling
        let (clean_t2, final_d2) = finalize_turn_output(
            &state,
            &mut core,
            2,
            "SUBTEXT: cold breeze\n@ATTIRE: char.cloak=removed",
            "\"It's chilly.\"\nSTATE_PATCH: [mood=\"Calm\"]",
            false,
        );
        assert!(!clean_t2.contains("@ATTIRE"));
        assert!(!final_d2.contains("STATE_PATCH"));
        assert_eq!(core.character_attire, "Completely undressed / naked");

        let _ = std::fs::remove_dir_all(&dir);
    }
}

