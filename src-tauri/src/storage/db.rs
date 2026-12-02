use r2d2::{Pool, PooledConnection};
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::{params, Connection, Result as SqlResult};
use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;
use uuid::Uuid;
use crate::cards::types::CharacterCardData;
use crate::lorebook::engine::{InsertionPosition, Lorebook, LorebookEntry, SelectiveLogic};
use crate::memory::types::{CoreMemoryState, EpisodicMemoryRecord, MemoryCategory};
use crate::personas::UserPersona;

pub type DbPool = Pool<SqliteConnectionManager>;
pub type PooledConn = PooledConnection<SqliteConnectionManager>;

const CURRENT_SCHEMA_VERSION: i32 = 2;
const MAX_AVATAR_BYTES: u64 = 20 * 1024 * 1024;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CharacterSummary {
    pub id: String,
    pub name: String,
    pub description: String,
    pub avatar_url: Option<String>,
    pub first_mes: String,
    pub tags: Vec<String>,
    pub created_at: i64,
    #[serde(default)]
    pub creator: Option<String>,
    #[serde(default)]
    pub description_html: Option<String>,
    #[serde(default)]
    pub alternate_greetings_count: usize,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ChatSessionSummary {
    pub id: String,
    pub character_id: String,
    pub title: String,
    pub user_name: String,
    #[serde(default)]
    pub persona_id: Option<String>,
    pub message_count: u32,
    pub last_message_preview: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct LoadedMessage {
    pub id: String,
    pub role: String,
    pub thought: Option<String>,
    pub dialogue: String,
    pub turn_index: u32,
    pub swipe_index: u32,
    pub swipes: Vec<String>,
    pub swipe_thoughts: Vec<String>,
    pub current_swipe: u32,
    pub created_at: i64,
}

pub struct Database;

impl Database {
    /// Apply standard WAL + performance PRAGMAs to any newly opened SQLite connection.
    pub fn apply_connection_pragmas(conn: &Connection) -> SqlResult<()> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = OFF;
             PRAGMA busy_timeout = 5000;
             PRAGMA mmap_size = 268435456;
             PRAGMA temp_store = MEMORY;
             PRAGMA cache_size = -16000;",
        )
    }

    /// Run `PRAGMA quick_check(1)` to detect database page corruption.
    pub fn verify_integrity(conn: &Connection) -> SqlResult<bool> {
        let res: String = conn.query_row("PRAGMA quick_check(1);", [], |r| r.get(0))?;
        Ok(res.trim().eq_ignore_ascii_case("ok"))
    }

    /// Atomically snapshot the live WAL database to `dest_path` using SQLite `VACUUM INTO`.
    pub fn backup_to_file<P: AsRef<Path>>(conn: &Connection, dest_path: P) -> SqlResult<()> {
        let dest = dest_path.as_ref();
        if let Some(parent) = dest.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if dest.exists() {
            let _ = std::fs::remove_file(dest);
        }
        let dest_str = dest.to_string_lossy().to_string();
        conn.execute("VACUUM INTO ?1;", params![dest_str])?;
        Ok(())
    }

    /// Truncate WAL journal back into the main database file safely.
    pub fn wal_checkpoint(conn: &Connection) -> SqlResult<()> {
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
    }

    /// Create an r2d2 SQLite connection pool, verifying integrity and running migrations once.
    pub fn create_pool<P: AsRef<Path>>(path: P) -> Result<DbPool, String> {
        let db_path = path.as_ref();
        if let Some(parent) = db_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed to create DB directory: {}", e))?;
            }
        }

        // Verify existing DB integrity; quarantine corrupt file if unreadable
        if db_path.exists() && std::fs::metadata(db_path).map(|m| m.len() > 0).unwrap_or(false) {
            let integrity_ok = match Self::init_connection(db_path) {
                Ok(conn) => Self::verify_integrity(&conn).unwrap_or(false),
                Err(_) => false,
            };
            if !integrity_ok {
                let ts = chrono::Utc::now().timestamp();
                let corrupt_path = db_path.with_extension(format!("db.corrupt.{}", ts));
                let _ = std::fs::rename(db_path, &corrupt_path);
                let wal_path = db_path.with_extension("db-wal");
                let shm_path = db_path.with_extension("db-shm");
                if wal_path.exists() {
                    let _ = std::fs::remove_file(&wal_path);
                }
                if shm_path.exists() {
                    let _ = std::fs::remove_file(&shm_path);
                }
                log::error!(
                    "SQLite integrity check failed; quarantined corrupt DB to {:?}",
                    corrupt_path
                );
            }
        }

        let init_conn = Self::init_connection(db_path)
            .map_err(|e| format!("Failed to initialize SQLite schema: {}", e))?;

        // Maintain a rolling startup backup when DB has characters/sessions
        if let Some(parent) = db_path.parent() {
            let has_data: bool = init_conn
                .query_row("SELECT EXISTS(SELECT 1 FROM characters LIMIT 1);", [], |r| r.get(0))
                .unwrap_or(false);
            if has_data {
                let backup_dir = parent.join("backups");
                let latest_backup = backup_dir.join("offline_roleplay_engine.latest.db");
                let should_backup = match std::fs::metadata(&latest_backup).and_then(|m| m.modified()) {
                    Ok(modified) => modified.elapsed().map(|d| d.as_secs() > 3600).unwrap_or(true),
                    Err(_) => true,
                };
                if should_backup {
                    let _ = Self::backup_to_file(&init_conn, &latest_backup);
                }
            }
        }
        drop(init_conn);

        let manager = SqliteConnectionManager::file(db_path).with_init(|conn| {
            Self::apply_connection_pragmas(conn)
        });

        Pool::builder()
            .max_size(12)
            .connection_timeout(Duration::from_secs(10))
            .build(manager)
            .map_err(|e| format!("Failed to build SQLite connection pool: {}", e))
    }

    /// Initialize database connection with WAL mode and run version-guarded schema/migrations
    pub fn init_connection<P: AsRef<Path>>(path: P) -> SqlResult<Connection> {
        let conn = Connection::open(path)?;
        Self::apply_connection_pragmas(&conn)?;

        let user_version: i32 = conn
            .query_row("PRAGMA user_version;", [], |r| r.get(0))
            .unwrap_or(0);

        if user_version >= CURRENT_SCHEMA_VERSION {
            return Ok(conn);
        }

        let schema_sql = include_str!("schema.sql");
        conn.execute_batch(schema_sql)?;

        // Ensure optional migration columns exist (idempotent for older DBs)
        let alter_statements = [
            "ALTER TABLE characters ADD COLUMN avatar_path TEXT;",
            "ALTER TABLE characters ADD COLUMN card_json TEXT;",
            "ALTER TABLE characters ADD COLUMN appearance TEXT DEFAULT '';",
            "ALTER TABLE characters ADD COLUMN clothing TEXT DEFAULT '';",
            "ALTER TABLE core_memory_snapshots ADD COLUMN character_attire TEXT DEFAULT '';",
            "ALTER TABLE core_memory_snapshots ADD COLUMN user_attire TEXT DEFAULT '';",
            "ALTER TABLE sessions ADD COLUMN persona_id TEXT;",
            "ALTER TABLE characters ADD COLUMN appearance_prose TEXT NOT NULL DEFAULT '';",
            "ALTER TABLE characters ADD COLUMN wardrobe_prose TEXT NOT NULL DEFAULT '';",
            "ALTER TABLE characters ADD COLUMN default_attire_json TEXT NOT NULL DEFAULT '[]';",
            "ALTER TABLE characters ADD COLUMN signature_features_json TEXT NOT NULL DEFAULT '[]';",
            "ALTER TABLE characters ADD COLUMN visual_source TEXT NOT NULL DEFAULT 'card_raw';",
            "ALTER TABLE characters ADD COLUMN avatar_sha256 TEXT;",
            "ALTER TABLE characters ADD COLUMN visual_updated_at TEXT;",
            "ALTER TABLE core_memory_snapshots ADD COLUMN character_attire_json TEXT NOT NULL DEFAULT '[]';",
            "ALTER TABLE core_memory_snapshots ADD COLUMN garment_slots_json TEXT NOT NULL DEFAULT '[]';",
            "ALTER TABLE core_memory_snapshots ADD COLUMN user_slots_json TEXT NOT NULL DEFAULT '[]';",
            "ALTER TABLE core_memory_snapshots ADD COLUMN character_posture TEXT DEFAULT 'Unspecified';",
            "ALTER TABLE core_memory_snapshots ADD COLUMN user_posture TEXT DEFAULT 'Unspecified';",
            "ALTER TABLE episodic_memories ADD COLUMN embedding BLOB;",
        ];
        for sql in &alter_statements {
            let _ = conn.execute(sql, []);
        }

        conn.execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_characters_visual_source ON characters(visual_source);
             CREATE INDEX IF NOT EXISTS idx_sessions_character ON sessions(character_id, updated_at DESC);
             CREATE INDEX IF NOT EXISTS idx_messages_session_turn_swipe ON messages(session_id, turn_index, role, swipe_index);
             CREATE INDEX IF NOT EXISTS idx_episodic_session_turn ON episodic_memories(session_id, created_at_turn);
             CREATE INDEX IF NOT EXISTS idx_char_lorebooks_book ON character_lorebooks(lorebook_id);
             CREATE INDEX IF NOT EXISTS idx_char_personas_persona ON character_personas(persona_id);",
        )?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS user_personas (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                avatar_path TEXT,
                gender_identity TEXT NOT NULL DEFAULT '',
                pronouns TEXT NOT NULL DEFAULT '',
                age TEXT NOT NULL DEFAULT '',
                physical_appearance TEXT NOT NULL DEFAULT '',
                default_clothing_json TEXT NOT NULL DEFAULT '[]',
                personality_traits_json TEXT NOT NULL DEFAULT '[]',
                backstory TEXT NOT NULL DEFAULT '',
                speech_style TEXT NOT NULL DEFAULT '',
                is_default INTEGER NOT NULL DEFAULT 0,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );",
            [],
        )?;
        conn.execute(
            "CREATE TABLE IF NOT EXISTS character_personas (
                character_id TEXT PRIMARY KEY,
                persona_id TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );",
            [],
        )?;

        // Seed default persona if table is empty
        let count_personas: i64 = conn.query_row("SELECT count(*) FROM user_personas;", [], |r| r.get(0)).unwrap_or(0);
        if count_personas == 0 {
            let now = chrono::Utc::now().timestamp_millis();
            conn.execute(
                "INSERT INTO user_personas (id, name, avatar_path, gender_identity, pronouns, age, physical_appearance, default_clothing_json, personality_traits_json, backstory, speech_style, is_default, created_at, updated_at)
                 VALUES ('default-user-persona', 'User', NULL, 'Non-binary', 'they/them', '24', 'Average height, expressive eyes, relaxed presence', '[\"Comfortable shirt\", \"Dark denim pants\", \"Casual sneakers\"]', '[\"Observant\", \"Supportive\", \"Adaptable\"]', 'A wandering adventurer traversing varied storyscapes.', 'Conversational, immersive, descriptive', 1, ?1, ?2);",
                rusqlite::params![now, now],
            )?;
        }

        conn.execute(
            "CREATE TABLE IF NOT EXISTS deleted_characters (
                id TEXT PRIMARY KEY,
                deleted_at INTEGER NOT NULL
            );",
            [],
        )?;

        // Migrate unattached sessions to the first available character
        let _ = conn.execute(
            "UPDATE sessions SET character_id = (SELECT id FROM characters WHERE id != '00000000-0000-0000-0000-000000000000' ORDER BY created_at DESC LIMIT 1) WHERE character_id = '' OR character_id = id OR character_id = '00000000-0000-0000-0000-000000000000';",
            [],
        );

        // Heal any existing messages corrupted with STATE_PATCH or multi-turn hallucinations
        if let Ok(mut stmt) = conn.prepare("SELECT id, dialogue_text FROM messages WHERE dialogue_text LIKE '%STATE_PATCH%' OR dialogue_text LIKE '%<|turn%' OR dialogue_text LIKE '%<start_of_turn%';") {
            let updates: Vec<(String, String)> = stmt
                .query_map([], |row| {
                    let id: String = row.get(0)?;
                    let text: String = row.get(1)?;
                    Ok((id, crate::stream::fsm::sanitize_roleplay_output(&text)))
                })
                .ok()
                .map(|iter| iter.flatten().collect())
                .unwrap_or_default();

            for (msg_id, clean_text) in updates {
                let _ = conn.execute(
                    "UPDATE messages SET dialogue_text = ?1 WHERE id = ?2;",
                    rusqlite::params![clean_text, msg_id],
                );
            }
        }

        conn.pragma_update(None, "user_version", CURRENT_SCHEMA_VERSION)?;
        Ok(conn)
    }

    /// Resolve an avatar file path or URL into a base64 Data URI or Web URL
    pub fn resolve_avatar_to_data_url(avatar_path_or_url: Option<&str>) -> Option<String> {
        let p = avatar_path_or_url?.trim();
        if p.is_empty() {
            return None;
        }
        if p.starts_with("http://") || p.starts_with("https://") || p.starts_with("data:") {
            return Some(p.to_string());
        }
        let path = std::path::Path::new(p);
        if path.is_file() {
            let within_limit = std::fs::metadata(path)
                .map(|m| m.len() <= MAX_AVATAR_BYTES)
                .unwrap_or(false);
            if !within_limit {
                return None;
            }
            if let Ok(bytes) = std::fs::read(path) {
                use base64::Engine;
                let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
                let mime = match ext.as_str() {
                    "webp" => "image/webp",
                    "png" => "image/png",
                    "gif" => "image/gif",
                    _ => "image/jpeg",
                };
                return Some(format!("data:{};base64,{}", mime, b64));
            }
        }
        None
    }

    /// Ensure a session and character record exist for the given session ID
    pub fn ensure_session(
        conn: &Connection,
        session_id: Uuid,
        character_name: &str,
        user_name: &str,
    ) -> SqlResult<()> {
        let sess_str = session_id.to_string();
        let exists: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sessions WHERE id = ?1);",
                params![&sess_str],
                |r| r.get(0),
            )
            .unwrap_or(false);
        if exists {
            return Ok(());
        }

        let now = chrono::Utc::now().timestamp_millis();
        let char_id_str = sess_str.clone();

        conn.execute(
            "INSERT OR IGNORE INTO characters (id, name, created_at) VALUES (?1, ?2, ?3);",
            params![&char_id_str, character_name, now],
        )?;

        conn.execute(
            "INSERT OR IGNORE INTO sessions (id, character_id, user_name, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5);",
            params![&sess_str, &char_id_str, user_name, now, now],
        )?;

        Ok(())
    }

    /// Ensure session exists and is explicitly tied to a specific character_id
    pub fn ensure_session_with_char_id(
        conn: &Connection,
        session_id: Uuid,
        character_id: &str,
        _character_name: &str,
        user_name: &str,
    ) -> SqlResult<()> {
        let now = chrono::Utc::now().timestamp_millis();
        conn.execute(
            "INSERT INTO sessions (id, character_id, user_name, title, created_at, updated_at)
             VALUES (?1, ?2, ?3, 'New Chat', ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET
                character_id = CASE WHEN sessions.character_id = '' OR sessions.character_id = sessions.id THEN ?2 ELSE sessions.character_id END,
                user_name = CASE WHEN ?3 != '' AND ?3 != 'User' AND ?3 != 'You' THEN ?3 ELSE sessions.user_name END,
                updated_at = ?5;",
            params![session_id.to_string(), character_id, user_name, now, now],
        )?;
        Ok(())
    }

    /// Insert or update a character card
    pub fn upsert_character(conn: &Connection, id: Uuid, card: &CharacterCardData) -> SqlResult<()> {
        let now = chrono::Utc::now().timestamp_millis();
        let card_json = serde_json::to_string(card).unwrap_or_default();
        let avatar_path = card.extensions.get("local_avatar")
            .or_else(|| card.extensions.get("avatar"))
            .and_then(|v| v.as_str());

        let attire_json = if card.default_attire.is_empty() {
            "[]".to_string()
        } else {
            serde_json::to_string(&card.default_attire).unwrap_or_else(|_| "[]".to_string())
        };
        let features_json = if card.signature_features.is_empty() {
            "[]".to_string()
        } else {
            serde_json::to_string(&card.signature_features).unwrap_or_else(|_| "[]".to_string())
        };

        conn.execute(
            "INSERT INTO characters (
                id, name, description, personality, scenario, first_mes, mes_example,
                system_prompt, post_history_instructions, creator_notes, avatar_path, card_json,
                appearance, clothing, created_at,
                appearance_prose, wardrobe_prose, default_attire_json, signature_features_json, visual_source
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20)
            ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                description = excluded.description,
                personality = excluded.personality,
                scenario = excluded.scenario,
                first_mes = excluded.first_mes,
                mes_example = excluded.mes_example,
                system_prompt = excluded.system_prompt,
                post_history_instructions = excluded.post_history_instructions,
                creator_notes = excluded.creator_notes,
                avatar_path = COALESCE(excluded.avatar_path, characters.avatar_path),
                card_json = excluded.card_json,
                appearance = excluded.appearance,
                clothing = excluded.clothing,
                appearance_prose = CASE WHEN excluded.appearance_prose != '' THEN excluded.appearance_prose ELSE characters.appearance_prose END,
                wardrobe_prose = CASE WHEN excluded.wardrobe_prose != '' THEN excluded.wardrobe_prose ELSE characters.wardrobe_prose END,
                default_attire_json = CASE WHEN excluded.default_attire_json != '[]' THEN excluded.default_attire_json ELSE characters.default_attire_json END,
                signature_features_json = CASE WHEN excluded.signature_features_json != '[]' THEN excluded.signature_features_json ELSE characters.signature_features_json END,
                visual_source = CASE WHEN excluded.visual_source != 'card_raw' AND excluded.visual_source != '' THEN excluded.visual_source ELSE characters.visual_source END,
                created_at = excluded.created_at;",
            params![
                id.to_string(),
                card.name,
                card.description,
                card.personality,
                card.scenario,
                card.first_mes,
                card.mes_example,
                card.system_prompt,
                card.post_history_instructions,
                card.creator_notes,
                avatar_path,
                card_json,
                card.appearance.as_deref().unwrap_or(""),
                card.clothing.as_deref().unwrap_or(""),
                now,
                card.appearance_prose.as_deref().unwrap_or(""),
                card.wardrobe_prose.as_deref().unwrap_or(""),
                attire_json,
                features_json,
                card.visual_source.as_deref().unwrap_or("card_raw")
            ],
        )?;
        Ok(())
    }

    /// Get all saved characters ordered by most recently created
    pub fn get_all_characters(conn: &Connection) -> SqlResult<Vec<CharacterSummary>> {
        Self::get_all_characters_with_dir(conn, None)
    }

    /// Get all saved characters, resolving relative avatar fallbacks against `data_dir` if provided
    pub fn get_all_characters_with_dir(
        conn: &Connection,
        data_dir: Option<&Path>,
    ) -> SqlResult<Vec<CharacterSummary>> {
        let mut stmt = conn.prepare(
            "SELECT id, name, description, first_mes, avatar_path, card_json, created_at
             FROM characters
             WHERE id != '00000000-0000-0000-0000-000000000000' AND name != 'Character'
             ORDER BY created_at DESC;"
        )?;

        let rows = stmt.query_map([], |row| {
            let id: String = row.get(0)?;
            let name: String = row.get(1)?;
            let description: String = row.get(2)?;
            let first_mes: String = row.get(3)?;
            let avatar_path: Option<String> = row.get(4)?;
            let card_json: Option<String> = row.get(5)?;
            let created_at: i64 = row.get(6)?;
            Ok((id, name, description, first_mes, avatar_path, card_json, created_at))
        })?;

        let chars_dir = data_dir
            .map(|d| d.join("characters"))
            .unwrap_or_else(|| std::path::PathBuf::from("data").join("characters"));

        let mut list = Vec::new();
        for r in rows {
            let (id, name, description, first_mes, avatar_path, card_json, created_at) = r?;
            let mut tags = Vec::new();
            let mut avatar_url = None;
            let mut creator = None;
            let mut description_html = None;
            let mut alternate_greetings_count = 0;

            if let Some(ref cj) = card_json {
                if let Ok(card) = serde_json::from_str::<CharacterCardData>(cj) {
                    tags = card.tags;
                    creator = card.extensions.get("creator").and_then(|v| v.as_str()).map(|s| s.to_string());
                    description_html = card.extensions.get("description_html").and_then(|v| v.as_str()).map(|s| s.to_string());
                    alternate_greetings_count = card.alternate_greetings.len();
                    if let Some(local) = card.extensions.get("local_avatar").and_then(|v| v.as_str()) {
                        avatar_url = Self::resolve_avatar_to_data_url(Some(local));
                    }
                    if avatar_url.is_none() {
                        if let Some(remote) = card.extensions.get("avatar").and_then(|v| v.as_str()) {
                            avatar_url = Self::resolve_avatar_to_data_url(Some(remote));
                        }
                    }
                }
            }

            if avatar_url.is_none() && avatar_path.is_some() {
                avatar_url = Self::resolve_avatar_to_data_url(avatar_path.as_deref());
            }

            if avatar_url.is_none() {
                let p_webp = chars_dir.join(format!("{}.webp", id));
                let p_png = chars_dir.join(format!("{}.png", id));
                if p_webp.exists() {
                    avatar_url = Self::resolve_avatar_to_data_url(p_webp.to_str());
                } else if p_png.exists() {
                    avatar_url = Self::resolve_avatar_to_data_url(p_png.to_str());
                }
            }

            list.push(CharacterSummary {
                id,
                name,
                description,
                avatar_url,
                first_mes,
                tags,
                created_at,
                creator,
                description_html,
                alternate_greetings_count,
            });
        }

        Ok(list)
    }

    /// Load full character card data by ID
    pub fn get_character_by_id(conn: &Connection, char_id: &str) -> SqlResult<Option<CharacterCardData>> {
        let mut stmt = conn.prepare(
            "SELECT id, name, description, personality, scenario, first_mes, mes_example,
                    system_prompt, post_history_instructions, creator_notes, avatar_path, card_json,
                    COALESCE(appearance, ''), COALESCE(clothing, ''),
                    appearance_prose, wardrobe_prose, default_attire_json, signature_features_json, visual_source
             FROM characters
             WHERE id = ?1;"
        )?;

        let mut rows = stmt.query(params![char_id])?;
        if let Some(row) = rows.next()? {
            let name: String = row.get(1)?;
            let description: String = row.get(2)?;
            let personality: String = row.get(3)?;
            let scenario: String = row.get(4)?;
            let first_mes: String = row.get(5)?;
            let mes_example: String = row.get(6)?;
            let system_prompt: Option<String> = row.get(7)?;
            let post_history_instructions: Option<String> = row.get(8)?;
            let creator_notes: Option<String> = row.get(9)?;
            let avatar_path: Option<String> = row.get(10)?;
            let card_json: Option<String> = row.get(11)?;
            let db_appearance: String = row.get(12).unwrap_or_default();
            let db_clothing: String = row.get(13).unwrap_or_default();
            let db_appearance_prose: Option<String> = row.get(14).ok();
            let db_wardrobe_prose: Option<String> = row.get(15).ok();
            let db_default_attire_json: Option<String> = row.get(16).ok();
            let db_signature_features_json: Option<String> = row.get(17).ok();
            let db_visual_source: Option<String> = row.get(18).ok();

            let mut card = if let Some(ref cj) = card_json {
                serde_json::from_str::<CharacterCardData>(cj).unwrap_or_else(|_| CharacterCardData {
                    name: name.clone(),
                    description: description.clone(),
                    personality: personality.clone(),
                    scenario: scenario.clone(),
                    first_mes: first_mes.clone(),
                    mes_example: mes_example.clone(),
                    system_prompt: system_prompt.clone(),
                    post_history_instructions: post_history_instructions.clone(),
                    creator_notes: creator_notes.clone(),
                    ..Default::default()
                })
            } else {
                CharacterCardData {
                    name: name.clone(),
                    description: description.clone(),
                    personality: personality.clone(),
                    scenario: scenario.clone(),
                    first_mes: first_mes.clone(),
                    mes_example: mes_example.clone(),
                    system_prompt: system_prompt.clone(),
                    post_history_instructions: post_history_instructions.clone(),
                    creator_notes: creator_notes.clone(),
                    ..Default::default()
                }
            };

            if card.appearance_prose.as_ref().map(|s| s.trim().is_empty()).unwrap_or(true) {
                card.appearance_prose = db_appearance_prose;
            }
            if card.wardrobe_prose.as_ref().map(|s| s.trim().is_empty()).unwrap_or(true) {
                card.wardrobe_prose = db_wardrobe_prose;
            }
            if card.default_attire.is_empty() {
                if let Some(ref att_json) = db_default_attire_json {
                    if let Ok(items) = serde_json::from_str::<Vec<String>>(att_json) {
                        card.default_attire = items;
                    }
                }
            }
            if card.signature_features.is_empty() {
                if let Some(ref feat_json) = db_signature_features_json {
                    if let Ok(feats) = serde_json::from_str::<Vec<String>>(feat_json) {
                        card.signature_features = feats;
                    }
                }
            }
            if card.visual_source.is_none() {
                card.visual_source = db_visual_source;
            }

            if let Some(ref ap) = card.appearance_prose {
                if !ap.trim().is_empty() && (card.appearance.as_ref().map(|s| s.trim().len() < ap.trim().len()).unwrap_or(true)) {
                    card.appearance = Some(ap.clone());
                }
            } else if card.appearance.as_ref().map(|s| s.trim().is_empty()).unwrap_or(true) && !db_appearance.trim().is_empty() {
                card.appearance = Some(db_appearance.clone());
            }

            if let Some(ref wp) = card.wardrobe_prose {
                if !wp.trim().is_empty() && (card.clothing.as_ref().map(|s| s.trim().len() < wp.trim().len()).unwrap_or(true)) {
                    card.clothing = Some(wp.clone());
                }
            } else if card.clothing.as_ref().map(|s| s.trim().is_empty()).unwrap_or(true) && !db_clothing.trim().is_empty() {
                card.clothing = Some(db_clothing.clone());
            }

            // Auto-enrich if still missing and persist back
            crate::cards::enrich_character_card(&mut card);
            if (db_appearance.trim().is_empty() && card.appearance.is_some())
                || (db_clothing.trim().is_empty() && card.clothing.is_some())
            {
                let _ = conn.execute(
                    "UPDATE characters SET appearance = ?1, clothing = ?2 WHERE id = ?3;",
                    params![
                        card.appearance.as_deref().unwrap_or(""),
                        card.clothing.as_deref().unwrap_or(""),
                        char_id
                    ],
                );
            }

            // Ensure avatar data url is populated in extensions and top-level fields
            let mut resolved_av = None;
            if let Some(ref ap) = avatar_path {
                if let Some(data_url) = Self::resolve_avatar_to_data_url(Some(ap)) {
                    card.extensions.insert("avatar".to_string(), serde_json::Value::String(data_url.clone()));
                    card.extensions.insert("local_avatar".to_string(), serde_json::Value::String(ap.clone()));
                    resolved_av = Some(data_url);
                }
            }
            if resolved_av.is_none() {
                if let Some(local) = card.extensions.get("local_avatar").and_then(|v| v.as_str()) {
                    if let Some(data_url) = Self::resolve_avatar_to_data_url(Some(local)) {
                        card.extensions.insert("avatar".to_string(), serde_json::Value::String(data_url.clone()));
                        resolved_av = Some(data_url);
                    }
                }
            }
            if let Some(ref av) = resolved_av {
                card.avatar = Some(av.clone());
                card.avatar_url = Some(av.clone());
            }

            Ok(Some(card))
        } else {
            Ok(None)
        }
    }

    /// Update character card fields including physical appearance, attire, and roleplay sheets
    pub fn update_character_details(
        conn: &Connection,
        id: &str,
        name: &str,
        description: &str,
        personality: &str,
        scenario: &str,
        appearance: Option<&str>,
        clothing: Option<&str>,
        first_mes: Option<&str>,
    ) -> SqlResult<()> {
        let tx = conn.unchecked_transaction()?;
        let app = appearance.unwrap_or("").trim();
        let clo = clothing.unwrap_or("").trim();

        if let Some(fm) = first_mes {
            tx.execute(
                "UPDATE characters SET name = ?1, description = ?2, personality = ?3, scenario = ?4, appearance = ?5, clothing = ?6, first_mes = ?7 WHERE id = ?8;",
                params![name, description, personality, scenario, app, clo, fm, id],
            )?;
        } else {
            tx.execute(
                "UPDATE characters SET name = ?1, description = ?2, personality = ?3, scenario = ?4, appearance = ?5, clothing = ?6 WHERE id = ?7;",
                params![name, description, personality, scenario, app, clo, id],
            )?;
        }

        // Also synchronize the stored card_json
        if let Ok(Some(mut c)) = Self::get_character_by_id(&tx, id) {
            c.name = name.to_string();
            c.description = description.to_string();
            c.personality = personality.to_string();
            c.scenario = scenario.to_string();
            c.appearance = Some(app.to_string());
            c.clothing = Some(clo.to_string());
            if let Some(fm) = first_mes {
                c.first_mes = fm.to_string();
            }
            if let Ok(updated_json) = serde_json::to_string(&c) {
                tx.execute(
                    "UPDATE characters SET card_json = ?1 WHERE id = ?2;",
                    params![updated_json, id],
                )?;
            }
        }

        tx.commit()?;
        Ok(())
    }

    /// Delete a character record by ID and cascade delete associated records atomically
    pub fn delete_character(conn: &Connection, char_id: &str) -> SqlResult<()> {
        let tx = conn.unchecked_transaction()?;
        let now = chrono::Utc::now().timestamp_millis();
        // Record in tombstone table so sync_disk_characters never re-imports it
        tx.execute(
            "INSERT OR REPLACE INTO deleted_characters (id, deleted_at) VALUES (?1, ?2);",
            params![char_id, now],
        )?;

        // Cascade delete child messages, snapshots, memories, bindings, and sessions
        tx.execute(
            "DELETE FROM messages WHERE session_id IN (SELECT id FROM sessions WHERE character_id = ?1);",
            params![char_id],
        )?;
        tx.execute(
            "DELETE FROM core_memory_snapshots WHERE session_id IN (SELECT id FROM sessions WHERE character_id = ?1);",
            params![char_id],
        )?;
        tx.execute(
            "DELETE FROM episodic_memories WHERE session_id IN (SELECT id FROM sessions WHERE character_id = ?1);",
            params![char_id],
        )?;
        tx.execute(
            "DELETE FROM character_lorebooks WHERE character_id = ?1;",
            params![char_id],
        )?;
        tx.execute(
            "DELETE FROM character_personas WHERE character_id = ?1;",
            params![char_id],
        )?;
        tx.execute(
            "DELETE FROM sessions WHERE character_id = ?1;",
            params![char_id],
        )?;
        tx.execute("DELETE FROM characters WHERE id = ?1;", params![char_id])?;
        tx.commit()?;
        Ok(())
    }

    /// Synchronize any `.card.json` or `.json` character files found in data/characters into SQLite
    pub fn sync_disk_characters(conn: &Connection, dir: &Path) -> SqlResult<()> {
        if !dir.exists() {
            return Ok(());
        }
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file() {
                    if let Some(ext) = path.extension().and_then(|s| s.to_str()) {
                        if ext.eq_ignore_ascii_case("json") {
                            if let Ok(content) = std::fs::read_to_string(&path) {
                                if let Ok(mut card) = crate::cards::parser::parse_character_card_json_str(&content) {
                                    let mut char_id = Uuid::new_v4();
                                    if let Some(cid) = card
                                        .extensions
                                        .get("card_id")
                                        .or_else(|| card.extensions.get("id"))
                                        .and_then(|v| v.as_str())
                                    {
                                        if let Ok(uid) = Uuid::parse_str(cid) {
                                            char_id = uid;
                                        }
                                    }

                                    // Skip if character was intentionally deleted
                                    let is_deleted: bool = conn.query_row(
                                        "SELECT 1 FROM deleted_characters WHERE id = ?1 LIMIT 1;",
                                        params![char_id.to_string()],
                                        |_| Ok(true),
                                    ).unwrap_or(false);
                                    if is_deleted {
                                        continue;
                                    }

                                    // Check if character already exists by id or by name
                                    let existing: Option<String> = conn.query_row(
                                        "SELECT id FROM characters WHERE id = ?1 OR name = ?2 LIMIT 1;",
                                        params![char_id.to_string(), card.name],
                                        |r| r.get(0),
                                    ).ok();

                                    let target_id = if let Some(eid) = existing {
                                        // Also verify the existing ID hasn't been tombstoned
                                        let existing_deleted: bool = conn.query_row(
                                            "SELECT 1 FROM deleted_characters WHERE id = ?1 LIMIT 1;",
                                            params![eid],
                                            |_| Ok(true),
                                        ).unwrap_or(false);
                                        if existing_deleted {
                                            continue;
                                        }
                                        Uuid::parse_str(&eid).unwrap_or(char_id)
                                    } else {
                                        char_id
                                    };

                                    // Check if avatar image file with matching ID exists nearby
                                    let avatar_candidates = [
                                        dir.join(format!("{}.webp", target_id)),
                                        dir.join(format!("{}.png", target_id)),
                                        dir.join(format!("{}.jpg", target_id)),
                                        dir.join(format!("{}.webp", char_id)),
                                        dir.join(format!("{}.png", char_id)),
                                        dir.join(format!("{}.jpg", char_id)),
                                    ];
                                    for cand in &avatar_candidates {
                                        if cand.exists() {
                                            card.extensions.insert("local_avatar".to_string(), serde_json::Value::String(cand.to_string_lossy().to_string()));
                                            break;
                                        }
                                    }

                                    let _ = Self::upsert_character(conn, target_id, &card);
                                }
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Insert a new chat turn / message
    pub fn insert_message(
        conn: &Connection,
        id: Uuid,
        session_id: Uuid,
        parent_id: Option<Uuid>,
        role: &str,
        thought_raw: Option<&str>,
        dialogue_text: &str,
        turn_index: u32,
        swipe_index: u32,
    ) -> SqlResult<()> {
        let now = chrono::Utc::now().timestamp_millis();
        let _ = Self::ensure_session(conn, session_id, "Character", "User");

        conn.execute(
            "INSERT INTO messages (
                id, session_id, parent_id, role, thought_raw, dialogue_text,
                turn_index, swipe_index, created_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9);",
            params![
                id.to_string(),
                session_id.to_string(),
                parent_id.map(|u| u.to_string()),
                role,
                thought_raw,
                dialogue_text,
                turn_index,
                swipe_index,
                now
            ],
        )?;

        // Update session's updated_at timestamp
        let _ = conn.execute(
            "UPDATE sessions SET updated_at = ?1 WHERE id = ?2;",
            params![now, session_id.to_string()],
        );

        // Auto-name session from first user message
        if role == "user" && !dialogue_text.starts_with('[') {
            let title_candidate = dialogue_text.trim().lines().next().unwrap_or("").trim();
            let short_title = if title_candidate.chars().count() > 40 {
                let s: String = title_candidate.chars().take(37).collect();
                format!("{}...", s)
            } else {
                title_candidate.to_string()
            };
            if !short_title.is_empty() {
                let _ = conn.execute(
                    "UPDATE sessions SET title = ?1 WHERE id = ?2 AND (title = 'New Chat' OR title = 'New Story');",
                    params![short_title, session_id.to_string()],
                );
            }
        }

        Ok(())
    }

    /// Create a brand new session for a character
    pub fn create_session(
        conn: &Connection,
        session_id: Uuid,
        character_id: &str,
        user_name: &str,
        persona_id: Option<&str>,
        title: &str,
    ) -> SqlResult<()> {
        let now = chrono::Utc::now().timestamp_millis();
        conn.execute(
            "INSERT INTO sessions (id, character_id, user_name, persona_id, title, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6);",
            params![session_id.to_string(), character_id, user_name, persona_id, title, now],
        )?;
        Ok(())
    }

    /// Fork / Branch a chat session up to a specific turn index, preserving tree links & memory snapshots
    pub fn branch_session(
        conn: &Connection,
        source_session_id: &str,
        new_session_id: Uuid,
        character_id: &str,
        user_name: &str,
        up_to_turn: u32,
        title: &str,
    ) -> SqlResult<ChatSessionSummary> {
        let tx = conn.unchecked_transaction()?;
        let now = chrono::Utc::now().timestamp_millis();
        let new_sess_str = new_session_id.to_string();

        let source_persona_id: Option<String> = tx
            .query_row(
                "SELECT persona_id FROM sessions WHERE id = ?1;",
                params![source_session_id],
                |r| r.get(0),
            )
            .ok()
            .flatten();

        tx.execute(
            "INSERT INTO sessions (id, character_id, user_name, persona_id, title, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6);",
            params![&new_sess_str, character_id, user_name, &source_persona_id, title, now],
        )?;

        let msg_rows: Vec<(String, Option<String>, String, Option<String>, String, u32, u32, i64)> = {
            let mut stmt = tx.prepare(
                "SELECT id, parent_id, role, thought_raw, dialogue_text, turn_index, swipe_index, created_at
                 FROM messages
                 WHERE session_id = ?1 AND turn_index <= ?2
                 ORDER BY turn_index ASC, CASE WHEN role = 'user' THEN 0 ELSE 1 END ASC, swipe_index ASC, created_at ASC;",
            )?;
            let mapped = stmt.query_map(params![source_session_id, up_to_turn], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                    row.get(7)?,
                ))
            })?;
            mapped.collect::<SqlResult<Vec<_>>>()?
        };

        let mut msg_id_map: HashMap<String, String> = HashMap::with_capacity(msg_rows.len());
        for (old_id, ..) in &msg_rows {
            msg_id_map.insert(old_id.clone(), Uuid::new_v4().to_string());
        }

        let mut count = 0u32;
        let mut last_preview = String::new();
        for (old_id, old_parent_id, role, thought_raw, dialogue_text, turn_index, swipe_index, created_at) in msg_rows {
            let new_msg_id = msg_id_map.get(&old_id).cloned().unwrap_or_else(|| Uuid::new_v4().to_string());
            let new_parent_id = old_parent_id.and_then(|pid| msg_id_map.get(&pid).cloned());
            tx.execute(
                "INSERT INTO messages (id, session_id, parent_id, role, thought_raw, dialogue_text, turn_index, swipe_index, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9);",
                params![
                    new_msg_id,
                    &new_sess_str,
                    new_parent_id,
                    role,
                    thought_raw,
                    dialogue_text,
                    turn_index,
                    swipe_index,
                    created_at
                ],
            )?;
            last_preview = dialogue_text;
            count += 1;
        }

        // Copy core_memory_snapshots up to `up_to_turn`
        let snap_rows: Vec<(u32, String, String, String, String, String, String, f64, f64, f64, f64, String, String, String, String, String, String, String, i64)> = {
            let mut stmt = tx.prepare(
                "SELECT turn_index, message_id, current_mood, current_scene_location,
                        hidden_character_goal, COALESCE(character_attire, ''), COALESCE(user_attire, ''),
                        valence, arousal, tension, trust_score, intimacy_stage,
                        known_user_secrets, active_promises,
                        COALESCE(garment_slots_json, '[]'), COALESCE(user_slots_json, '[]'),
                        COALESCE(character_posture, 'Unspecified'), COALESCE(user_posture, 'Unspecified'),
                        created_at
                 FROM core_memory_snapshots
                 WHERE session_id = ?1 AND turn_index <= ?2
                 ORDER BY turn_index ASC, created_at ASC;",
            )?;
            let mapped = stmt.query_map(params![source_session_id, up_to_turn], |r| {
                Ok((
                    r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?,
                    r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?,
                    r.get(8)?, r.get(9)?, r.get(10)?, r.get(11)?,
                    r.get(12)?, r.get(13)?, r.get(14)?, r.get(15)?,
                    r.get(16)?, r.get(17)?, r.get(18)?,
                ))
            })?;
            mapped.collect::<SqlResult<Vec<_>>>()?
        };
        for (turn_idx, old_msg_id, mood, loc, goal, c_att, u_att, val, aro, ten, trust, intm, sec, prom, g_slots, u_slots, c_pos, u_pos, c_at) in snap_rows {
            let new_snap_id = Uuid::new_v4().to_string();
            let mapped_msg_id = msg_id_map.get(&old_msg_id).cloned().unwrap_or(old_msg_id);
            tx.execute(
                "INSERT INTO core_memory_snapshots (
                    id, session_id, turn_index, message_id, current_mood,
                    current_scene_location, hidden_character_goal, character_attire, user_attire,
                    valence, arousal, tension, trust_score, intimacy_stage,
                    known_user_secrets, active_promises, garment_slots_json, user_slots_json,
                    character_posture, user_posture, created_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21);",
                params![
                    new_snap_id, &new_sess_str, turn_idx, mapped_msg_id, mood,
                    loc, goal, c_att, u_att, val, aro, ten, trust, intm,
                    sec, prom, g_slots, u_slots, c_pos, u_pos, c_at
                ],
            )?;
        }

        // Copy episodic_memories up to `up_to_turn`
        let ep_rows: Vec<(String, i64, String, String, Option<Vec<u8>>, u32, u32, u32, f64, f64, Option<String>, i32, i64)> = {
            let mut stmt = tx.prepare(
                "SELECT id, category, summary_text, subject_predicate_tag, embedding,
                        created_at_turn, last_recalled_turn, recall_count, emotional_arousal,
                        supersession_factor, superseded_by, is_archived, created_at
                 FROM episodic_memories
                 WHERE session_id = ?1 AND created_at_turn <= ?2;",
            )?;
            let mapped = stmt.query_map(params![source_session_id, up_to_turn], |r| {
                Ok((
                    r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?,
                    r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?,
                    r.get(10)?, r.get(11)?, r.get(12)?,
                ))
            })?;
            mapped.collect::<SqlResult<Vec<_>>>()?
        };
        let mut ep_id_map: HashMap<String, String> = HashMap::with_capacity(ep_rows.len());
        for (old_ep_id, ..) in &ep_rows {
            ep_id_map.insert(old_ep_id.clone(), Uuid::new_v4().to_string());
        }
        for (old_ep_id, cat, summary, tag, emb, c_turn, l_turn, r_cnt, aro, sup_fac, old_sup_by, archived, c_at) in ep_rows {
            let new_ep_id = ep_id_map.get(&old_ep_id).cloned().unwrap_or_else(|| Uuid::new_v4().to_string());
            let new_sup_by = old_sup_by.and_then(|s| ep_id_map.get(&s).cloned());
            tx.execute(
                "INSERT INTO episodic_memories (
                    id, session_id, category, summary_text, subject_predicate_tag,
                    embedding, created_at_turn, last_recalled_turn, recall_count, emotional_arousal,
                    supersession_factor, superseded_by, is_archived, created_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14);",
                params![
                    new_ep_id, &new_sess_str, cat, summary, tag,
                    emb, c_turn, l_turn, r_cnt, aro, sup_fac, new_sup_by, archived, c_at
                ],
            )?;
        }

        tx.commit()?;

        let short_preview = if last_preview.chars().count() > 80 {
            let s: String = last_preview.chars().take(77).collect();
            format!("{}...", s)
        } else {
            last_preview
        };

        Ok(ChatSessionSummary {
            id: new_sess_str,
            character_id: character_id.to_string(),
            title: title.to_string(),
            user_name: user_name.to_string(),
            persona_id: source_persona_id,
            message_count: count,
            last_message_preview: short_preview,
            created_at: now,
            updated_at: now,
        })
    }

    /// Get all chat sessions for a specific character, ordered by latest updated_at
    pub fn get_sessions_for_character(
        conn: &Connection,
        character_id: &str,
    ) -> SqlResult<Vec<ChatSessionSummary>> {
        let mut stmt = conn.prepare(
            "SELECT s.id, s.character_id, s.title, s.user_name, s.persona_id, s.created_at, s.updated_at,
                    (SELECT COUNT(*) FROM messages m WHERE m.session_id = s.id) as msg_count,
                    (SELECT dialogue_text FROM messages m WHERE m.session_id = s.id ORDER BY turn_index DESC, swipe_index DESC LIMIT 1) as last_preview
             FROM sessions s
             WHERE s.character_id = ?1
             ORDER BY s.updated_at DESC;"
        )?;

        let rows = stmt.query_map(params![character_id], |row| {
            let id: String = row.get(0)?;
            let char_id: String = row.get(1)?;
            let title: String = row.get(2)?;
            let user_name: String = row.get(3)?;
            let persona_id: Option<String> = row.get(4)?;
            let created_at: i64 = row.get(5)?;
            let updated_at: i64 = row.get(6)?;
            let message_count: u32 = row.get(7)?;
            let raw_preview: Option<String> = row.get(8)?;
            let last_message_preview = raw_preview.unwrap_or_else(|| "No messages yet".to_string());
            let short_preview = if last_message_preview.chars().count() > 80 {
                let s: String = last_message_preview.chars().take(77).collect();
                format!("{}...", s)
            } else {
                last_message_preview
            };

            Ok(ChatSessionSummary {
                id,
                character_id: char_id,
                title,
                user_name,
                persona_id,
                message_count,
                last_message_preview: short_preview,
                created_at,
                updated_at,
            })
        })?;

        let mut list = Vec::new();
        for r in rows {
            if let Ok(item) = r {
                list.push(item);
            }
        }
        Ok(list)
    }

    /// Load full message history with all swipes for a session
    pub fn load_session_messages(
        conn: &Connection,
        session_id: &str,
    ) -> SqlResult<Vec<LoadedMessage>> {
        let mut stmt = conn.prepare(
            "SELECT id, role, thought_raw, dialogue_text, turn_index, swipe_index, created_at
             FROM messages
             WHERE session_id = ?1
             ORDER BY turn_index ASC, CASE WHEN role = 'user' THEN 0 ELSE 1 END ASC, swipe_index ASC, created_at ASC;"
        )?;

        struct RawMsg {
            id: String,
            role: String,
            thought: Option<String>,
            dialogue: String,
            turn_index: u32,
            swipe_index: u32,
            created_at: i64,
        }

        let rows = stmt.query_map(params![session_id], |row| {
            Ok(RawMsg {
                id: row.get(0)?,
                role: row.get(1)?,
                thought: row.get(2)?,
                dialogue: row.get(3)?,
                turn_index: row.get(4)?,
                swipe_index: row.get(5)?,
                created_at: row.get(6)?,
            })
        })?;

        let mut all_msgs: Vec<RawMsg> = Vec::new();
        for r in rows {
            if let Ok(mut m) = r {
                // Filter out internal system continuation triggers
                if m.role == "user" && m.dialogue.starts_with("[Continue narrative") {
                    continue;
                }
                if m.role == "assistant" {
                    m.dialogue = crate::stream::fsm::sanitize_roleplay_output(&m.dialogue);
                }
                all_msgs.push(m);
            }
        }

        let mut result: Vec<LoadedMessage> = Vec::new();
        let mut i = 0;
        while i < all_msgs.len() {
            let cur = &all_msgs[i];
            if cur.role == "user" {
                // User messages are ALWAYS individual chat messages
                result.push(LoadedMessage {
                    id: cur.id.clone(),
                    role: "user".to_string(),
                    thought: None,
                    dialogue: cur.dialogue.clone(),
                    turn_index: cur.turn_index,
                    swipe_index: 0,
                    swipes: vec![cur.dialogue.clone()],
                    swipe_thoughts: vec![],
                    current_swipe: 0,
                    created_at: cur.created_at,
                });
                i += 1;
            } else {
                // Assistant turn: group all assistant swipes for this turn_index
                let turn_idx = cur.turn_index;
                let mut assistant_swipes: Vec<&RawMsg> = Vec::new();
                while i < all_msgs.len() && all_msgs[i].role == "assistant" && all_msgs[i].turn_index == turn_idx {
                    assistant_swipes.push(&all_msgs[i]);
                    i += 1;
                }

                if assistant_swipes.is_empty() {
                    i += 1;
                    continue;
                }

                assistant_swipes.sort_by_key(|m| m.swipe_index);
                let first = assistant_swipes[0];
                let last = match assistant_swipes.last() {
                    Some(l) => l,
                    None => {
                        i += 1;
                        continue;
                    }
                };

                let swipes: Vec<String> = assistant_swipes.iter().map(|m| m.dialogue.clone()).collect();
                let swipe_thoughts: Vec<String> = assistant_swipes.iter().map(|m| m.thought.clone().unwrap_or_default()).collect();
                let current_swipe = swipes.len().saturating_sub(1) as u32;

                result.push(LoadedMessage {
                    id: last.id.clone(),
                    role: "assistant".to_string(),
                    thought: last.thought.clone(),
                    dialogue: last.dialogue.clone(),
                    turn_index: turn_idx,
                    swipe_index: current_swipe,
                    swipes,
                    swipe_thoughts,
                    current_swipe,
                    created_at: first.created_at,
                });
            }
        }

        Ok(result)
    }

    /// Rename session title
    pub fn rename_session(conn: &Connection, session_id: &str, new_title: &str) -> SqlResult<()> {
        let now = chrono::Utc::now().timestamp_millis();
        conn.execute(
            "UPDATE sessions SET title = ?1, updated_at = ?2 WHERE id = ?3;",
            params![new_title, now, session_id],
        )?;
        Ok(())
    }

    /// Delete session and all linked messages and memories atomically
    pub fn delete_session(conn: &Connection, session_id: &str) -> SqlResult<()> {
        let tx = conn.unchecked_transaction()?;
        tx.execute("DELETE FROM messages WHERE session_id = ?1;", params![session_id])?;
        tx.execute("DELETE FROM core_memory_snapshots WHERE session_id = ?1;", params![session_id])?;
        tx.execute("DELETE FROM episodic_memories WHERE session_id = ?1;", params![session_id])?;
        tx.execute("DELETE FROM sessions WHERE id = ?1;", params![session_id])?;
        tx.commit()?;
        Ok(())
    }

    /// Update an existing message's dialogue text
    pub fn update_message(conn: &Connection, message_id: &str, new_dialogue: &str) -> SqlResult<()> {
        conn.execute(
            "UPDATE messages SET dialogue_text = ?1 WHERE id = ?2;",
            params![new_dialogue, message_id],
        )?;
        Ok(())
    }

    /// Delete a message by ID
    pub fn delete_message_by_id(conn: &Connection, message_id: &str) -> SqlResult<()> {
        conn.execute("DELETE FROM messages WHERE id = ?1;", params![message_id])?;
        Ok(())
    }

    /// Save CoreMemory snapshot for a specific turn
    pub fn save_core_memory_snapshot(
        conn: &Connection,
        id: Uuid,
        state: &CoreMemoryState,
        message_id: Uuid,
    ) -> SqlResult<()> {
        let now = chrono::Utc::now().timestamp_millis();
        let _ = Self::ensure_session(conn, state.session_id, "Character", &state.user_name);

        let secrets_json = serde_json::to_string(&state.known_user_secrets).unwrap_or_else(|_| "[]".to_string());
        let promises_json = serde_json::to_string(&state.active_promises).unwrap_or_else(|_| "[]".to_string());
        let garment_slots_json = serde_json::to_string(&state.garment_slots).unwrap_or_else(|_| "[]".to_string());
        let user_slots_json = serde_json::to_string(&state.user_garment_slots).unwrap_or_else(|_| "[]".to_string());

        conn.execute(
            "INSERT INTO core_memory_snapshots (
                id, session_id, turn_index, message_id, current_mood,
                current_scene_location, hidden_character_goal, character_attire, user_attire,
                valence, arousal, tension, trust_score, intimacy_stage,
                known_user_secrets, active_promises, garment_slots_json, user_slots_json,
                character_posture, user_posture, created_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21);",
            params![
                id.to_string(),
                state.session_id.to_string(),
                state.turn_index,
                message_id.to_string(),
                state.current_mood,
                state.current_scene_location,
                state.hidden_character_goal,
                state.character_attire,
                state.user_attire,
                state.valence,
                state.arousal,
                state.tension,
                state.trust_score,
                state.intimacy_stage,
                secrets_json,
                promises_json,
                garment_slots_json,
                user_slots_json,
                state.character_posture,
                state.user_posture,
                now
            ],
        )?;
        Ok(())
    }

    fn map_core_memory_row(row: &rusqlite::Row<'_>, session_user_name: &str) -> SqlResult<CoreMemoryState> {
        let sess_str: String = row.get(1)?;
        let turn_index: u32 = row.get(2)?;
        let current_mood: String = row.get(3)?;
        let current_scene_location: String = row.get(4)?;
        let hidden_character_goal: String = row.get(5)?;
        let character_attire: String = row.get(6)?;
        let user_attire: String = row.get(7)?;
        let valence: f32 = row.get(8)?;
        let arousal: f32 = row.get(9)?;
        let tension: f32 = row.get(10)?;
        let trust_score: f32 = row.get(11)?;
        let intimacy_stage: String = row.get(12)?;
        let secrets_json: String = row.get(13)?;
        let promises_json: String = row.get(14)?;
        let garment_slots_json: String = row.get(15)?;
        let user_slots_json: String = row.get(16)?;
        let character_posture: String = row.get(17)?;
        let user_posture: String = row.get(18)?;

        let known_user_secrets: Vec<String> = serde_json::from_str(&secrets_json).unwrap_or_default();
        let active_promises: Vec<String> = serde_json::from_str(&promises_json).unwrap_or_default();
        let garment_slots = serde_json::from_str(&garment_slots_json).unwrap_or_default();
        let user_garment_slots = serde_json::from_str(&user_slots_json).unwrap_or_default();
        let sess_uuid = Uuid::parse_str(&sess_str).unwrap_or_else(|_| Uuid::nil());

        Ok(CoreMemoryState {
            session_id: sess_uuid,
            turn_index,
            current_mood,
            current_scene_location,
            character_posture,
            user_posture,
            hidden_character_goal,
            character_attire,
            user_attire,
            garment_slots,
            user_garment_slots,
            valence,
            arousal,
            tension,
            user_name: session_user_name.to_string(),
            trust_score,
            intimacy_stage,
            known_user_secrets,
            active_promises,
        })
    }

    fn lookup_session_user_name(conn: &Connection, session_id: &str) -> String {
        conn.query_row(
            "SELECT user_name FROM sessions WHERE id = ?1;",
            params![session_id],
            |r| r.get::<_, String>(0),
        )
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "User".to_string())
    }

    /// Retrieve the most recent CoreMemoryState for a session
    pub fn get_latest_core_memory_snapshot(
        conn: &Connection,
        session_id: &str,
    ) -> SqlResult<Option<CoreMemoryState>> {
        let user_name = Self::lookup_session_user_name(conn, session_id);
        let mut stmt = conn.prepare(
            "SELECT id, session_id, turn_index, current_mood, current_scene_location,
                    hidden_character_goal, COALESCE(character_attire, ''), COALESCE(user_attire, ''),
                    valence, arousal, tension, trust_score, intimacy_stage,
                    known_user_secrets, active_promises,
                    COALESCE(garment_slots_json, '[]'), COALESCE(user_slots_json, '[]'),
                    COALESCE(character_posture, 'Unspecified'), COALESCE(user_posture, 'Unspecified')
             FROM core_memory_snapshots
             WHERE session_id = ?1
             ORDER BY turn_index DESC, created_at DESC
             LIMIT 1;"
        )?;

        let mut rows = stmt.query(params![session_id])?;
        if let Some(row) = rows.next()? {
            Ok(Some(Self::map_core_memory_row(row, &user_name)?))
        } else {
            Ok(None)
        }
    }

    /// Encode a 384-d float slice into a little-endian byte BLOB (1536 bytes for 384 floats)
    pub fn encode_embedding_blob(embedding: &[f32]) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(embedding.len() * 4);
        for &val in embedding {
            bytes.extend_from_slice(&val.to_le_bytes());
        }
        bytes
    }

    /// Decode a little-endian byte BLOB back into a Vec<f32>
    pub fn decode_embedding_blob(blob: Option<&[u8]>) -> Vec<f32> {
        let Some(bytes) = blob else {
            return Vec::new();
        };
        if bytes.is_empty() {
            return Vec::new();
        }
        if bytes.len() % 4 == 0 {
            bytes
                .chunks_exact(4)
                .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                .collect()
        } else {
            serde_json::from_slice::<Vec<f32>>(bytes).unwrap_or_default()
        }
    }

    /// Upsert an episodic memory record with a real 384-d dense vector BLOB
    pub fn upsert_episodic_memory(conn: &Connection, record: &EpisodicMemoryRecord) -> SqlResult<()> {
        let _ = Self::ensure_session(conn, record.session_id, "Character", "User");

        // Guarantee a real, non-zero 384-d vector before writing to SQLite
        let active_embedding = if record.embedding.len() == 384
            && record.embedding.iter().any(|&x| x.abs() > 1e-6)
        {
            record.embedding.clone()
        } else {
            crate::memory::decay::embed_text_passage(&record.summary_text)
        };
        let embedding_blob = Self::encode_embedding_blob(&active_embedding);

        // Check if a record for this (session_id, created_at_turn) already exists
        let existing_id: Option<String> = conn
            .query_row(
                "SELECT id FROM episodic_memories WHERE session_id = ?1 AND created_at_turn = ?2 LIMIT 1;",
                params![record.session_id.to_string(), record.created_at_turn],
                |r| r.get(0),
            )
            .ok();

        let target_id = existing_id.unwrap_or_else(|| record.id.to_string());

        conn.execute(
            "INSERT INTO episodic_memories (
                id, session_id, category, summary_text, subject_predicate_tag,
                embedding, created_at_turn, last_recalled_turn, recall_count, emotional_arousal,
                supersession_factor, superseded_by, is_archived, created_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
            ON CONFLICT(id) DO UPDATE SET
                category = CASE WHEN excluded.category > episodic_memories.category THEN excluded.category ELSE episodic_memories.category END,
                summary_text = CASE WHEN length(excluded.summary_text) >= length(episodic_memories.summary_text) THEN excluded.summary_text ELSE episodic_memories.summary_text END,
                subject_predicate_tag = CASE WHEN excluded.subject_predicate_tag != '' THEN excluded.subject_predicate_tag ELSE episodic_memories.subject_predicate_tag END,
                embedding = excluded.embedding,
                recall_count = excluded.recall_count,
                last_recalled_turn = excluded.last_recalled_turn,
                emotional_arousal = MAX(episodic_memories.emotional_arousal, excluded.emotional_arousal),
                supersession_factor = excluded.supersession_factor,
                superseded_by = excluded.superseded_by,
                is_archived = excluded.is_archived;",
            params![
                target_id,
                record.session_id.to_string(),
                record.category as u8,
                record.summary_text,
                record.subject_predicate_tag,
                embedding_blob,
                record.created_at_turn,
                record.last_recalled_turn,
                record.recall_count,
                record.emotional_arousal,
                record.supersession_factor,
                record.superseded_by.map(|u| u.to_string()),
                if record.is_archived { 1 } else { 0 },
                record.created_at
            ],
        )?;
        Ok(())
    }

    /// Load active episodic memories for a session including their 384-d dense embeddings
    pub fn load_active_episodic_memories(
        conn: &Connection,
        session_id: Uuid,
    ) -> SqlResult<Vec<EpisodicMemoryRecord>> {
        let mut stmt = conn.prepare(
            "SELECT id, session_id, category, summary_text, subject_predicate_tag,
                    embedding, created_at_turn, last_recalled_turn, recall_count, emotional_arousal,
                    supersession_factor, superseded_by, is_archived, created_at
             FROM episodic_memories
             WHERE session_id = ?1 AND is_archived = 0
             ORDER BY created_at_turn ASC;",
        )?;

        let rows = stmt.query_map(params![session_id.to_string()], |row| {
            let id_str: String = row.get(0)?;
            let sess_str: String = row.get(1)?;
            let cat_u8: u8 = row.get(2)?;
            let summary_text: String = row.get(3)?;
            let tag: String = row.get(4)?;
            let emb_blob: Option<Vec<u8>> = row.get(5).ok();
            let created_at_turn: u32 = row.get(6)?;
            let last_recalled_turn: u32 = row.get(7)?;
            let recall_count: u32 = row.get(8)?;
            let emotional_arousal: f32 = row.get(9)?;
            let supersession_factor: f32 = row.get(10)?;
            let superseded_str: Option<String> = row.get(11)?;
            let is_archived_i: i32 = row.get(12)?;
            let created_at: i64 = row.get(13)?;

            let mut embedding = Self::decode_embedding_blob(emb_blob.as_deref());
            if embedding.len() != 384 || embedding.iter().all(|&x| x.abs() < 1e-6) {
                embedding = crate::memory::decay::embed_text_passage(&summary_text);
            }

            Ok(EpisodicMemoryRecord {
                id: Uuid::parse_str(&id_str).unwrap_or_default(),
                session_id: Uuid::parse_str(&sess_str).unwrap_or_default(),
                category: MemoryCategory::from(cat_u8),
                summary_text,
                subject_predicate_tag: tag,
                embedding,
                created_at_turn,
                last_recalled_turn,
                recall_count,
                emotional_arousal,
                supersession_factor,
                superseded_by: superseded_str.and_then(|s| Uuid::parse_str(&s).ok()),
                is_archived: is_archived_i != 0,
                created_at,
            })
        })?;

        let mut list = Vec::new();
        for r in rows {
            list.push(r?);
        }
        Ok(list)
    }

    // ========================================================================
    // LOREBOOKS & WORLD INFO OPERATIONS
    // ========================================================================

    /// Get all lorebooks with their live entry count
    pub fn get_all_lorebooks(conn: &Connection) -> SqlResult<Vec<Lorebook>> {
        let mut stmt = conn.prepare(
            "SELECT l.id, l.name, l.description, COALESCE(e.cnt, 0) as entry_count, l.created_at, l.updated_at
             FROM lorebooks l
             LEFT JOIN (
                 SELECT lorebook_id, COUNT(*) as cnt
                 FROM lorebook_entries_v2
                 GROUP BY lorebook_id
             ) e ON l.id = e.lorebook_id
             ORDER BY l.updated_at DESC;"
        )?;

        let rows = stmt.query_map([], |row| {
            let id: String = row.get(0)?;
            let name: String = row.get(1)?;
            let description: String = row.get(2)?;
            let entry_count: i64 = row.get(3)?;
            let created_at: i64 = row.get(4)?;
            let updated_at: i64 = row.get(5)?;

            Ok(Lorebook {
                id,
                name,
                description,
                entry_count: usize::try_from(entry_count).unwrap_or(0),
                created_at,
                updated_at,
            })
        })?;

        let mut list = Vec::new();
        for r in rows {
            list.push(r?);
        }
        Ok(list)
    }

    /// Get single lorebook by ID
    pub fn get_lorebook(conn: &Connection, id: &str) -> SqlResult<Option<Lorebook>> {
        let mut stmt = conn.prepare(
            "SELECT l.id, l.name, l.description, COALESCE(e.cnt, 0) as entry_count, l.created_at, l.updated_at
             FROM lorebooks l
             LEFT JOIN (
                 SELECT lorebook_id, COUNT(*) as cnt
                 FROM lorebook_entries_v2
                 GROUP BY lorebook_id
             ) e ON l.id = e.lorebook_id
             WHERE l.id = ?1;"
        )?;

        let mut rows = stmt.query(params![id])?;
        if let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            let name: String = row.get(1)?;
            let description: String = row.get(2)?;
            let entry_count: i64 = row.get(3)?;
            let created_at: i64 = row.get(4)?;
            let updated_at: i64 = row.get(5)?;

            Ok(Some(Lorebook {
                id,
                name,
                description,
                entry_count: usize::try_from(entry_count).unwrap_or(0),
                created_at,
                updated_at,
            }))
        } else {
            Ok(None)
        }
    }

    /// Upsert lorebook collection
    pub fn upsert_lorebook(conn: &Connection, lorebook: &Lorebook) -> SqlResult<()> {
        let now = chrono::Utc::now().timestamp_millis();
        conn.execute(
            "INSERT INTO lorebooks (id, name, description, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                description = excluded.description,
                updated_at = excluded.updated_at;",
            params![
                lorebook.id,
                lorebook.name,
                lorebook.description,
                if lorebook.created_at == 0 { now } else { lorebook.created_at },
                now
            ],
        )?;
        Ok(())
    }

    /// Delete lorebook and cascade to entries and character attachments atomically
    pub fn delete_lorebook(conn: &Connection, id: &str) -> SqlResult<()> {
        let tx = conn.unchecked_transaction()?;
        tx.execute("DELETE FROM lorebook_entries_v2 WHERE lorebook_id = ?1;", params![id])?;
        tx.execute("DELETE FROM character_lorebooks WHERE lorebook_id = ?1;", params![id])?;
        tx.execute("DELETE FROM lorebooks WHERE id = ?1;", params![id])?;
        tx.commit()?;
        Ok(())
    }

    fn map_lorebook_entry_row(row: &rusqlite::Row<'_>) -> SqlResult<LorebookEntry> {
        let id: String = row.get(0)?;
        let lorebook_id: String = row.get(1)?;
        let name: String = row.get(2)?;
        let enabled: i32 = row.get(3)?;
        let constant: i32 = row.get(4)?;
        let keys_json: String = row.get(5)?;
        let secondary_keys_json: String = row.get(6)?;
        let selective_logic_raw: String = row.get(7)?;
        let regex_pattern: Option<String> = row.get(8)?;
        let case_sensitive: i32 = row.get(9)?;
        let match_whole_words: i32 = row.get(10)?;
        let exclude_recursion: i32 = row.get(11)?;
        let prevent_further_recursion: i32 = row.get(12)?;
        let scan_depth_override: Option<i64> = row.get(13)?;
        let priority: i32 = row.get(14)?;
        let insertion_order: i32 = row.get(15)?;
        let position_json: String = row.get(16)?;
        let content: String = row.get(17)?;

        let keys: Vec<String> = serde_json::from_str(&keys_json).unwrap_or_default();
        let secondary_keys: Vec<String> = serde_json::from_str(&secondary_keys_json).unwrap_or_default();
        let selective_logic: SelectiveLogic = serde_json::from_str(&selective_logic_raw)
            .or_else(|_| serde_json::from_str(&format!("\"{}\"", selective_logic_raw)))
            .unwrap_or_default();
        let position: InsertionPosition = serde_json::from_str(&position_json)
            .or_else(|_| serde_json::from_str(&format!("\"{}\"", position_json)))
            .unwrap_or_default();

        Ok(LorebookEntry {
            id,
            lorebook_id,
            name,
            enabled: enabled != 0,
            constant: constant != 0,
            keys,
            secondary_keys,
            selective_logic,
            regex_pattern,
            case_sensitive: case_sensitive != 0,
            match_whole_words: match_whole_words != 0,
            exclude_recursion: exclude_recursion != 0,
            prevent_further_recursion: prevent_further_recursion != 0,
            scan_depth_override: scan_depth_override.and_then(|v| usize::try_from(v).ok()),
            priority,
            insertion_order,
            position,
            content,
        })
    }

    /// Get all entries belonging to a lorebook
    pub fn get_lorebook_entries(conn: &Connection, lorebook_id: &str) -> SqlResult<Vec<LorebookEntry>> {
        let mut stmt = conn.prepare(
            "SELECT id, lorebook_id, name, enabled, constant, keys_json, secondary_keys_json,
                    selective_logic, regex_pattern, case_sensitive, match_whole_words,
                    exclude_recursion, prevent_further_recursion, scan_depth_override,
                    priority, insertion_order, position_json, content
             FROM lorebook_entries_v2
             WHERE lorebook_id = ?1
             ORDER BY priority DESC, insertion_order ASC, name ASC;"
        )?;

        let rows = stmt.query_map(params![lorebook_id], Self::map_lorebook_entry_row)?;
        let mut list = Vec::new();
        for r in rows {
            list.push(r?);
        }
        Ok(list)
    }

    /// Upsert lorebook entry
    pub fn upsert_lorebook_entry(conn: &Connection, entry: &LorebookEntry) -> SqlResult<()> {
        let now = chrono::Utc::now().timestamp_millis();
        let keys_json = serde_json::to_string(&entry.keys).unwrap_or_else(|_| "[]".to_string());
        let secondary_keys_json = serde_json::to_string(&entry.secondary_keys).unwrap_or_else(|_| "[]".to_string());
        let selective_logic_json = serde_json::to_string(&entry.selective_logic).unwrap_or_else(|_| "\"and_any\"".to_string());
        let position_json = serde_json::to_string(&entry.position).unwrap_or_else(|_| "\"after_char_defs\"".to_string());

        conn.execute(
            "INSERT INTO lorebook_entries_v2 (
                id, lorebook_id, name, enabled, constant, keys_json, secondary_keys_json,
                selective_logic, regex_pattern, case_sensitive, match_whole_words,
                exclude_recursion, prevent_further_recursion, scan_depth_override,
                priority, insertion_order, position_json, content, created_at, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20)
            ON CONFLICT(id) DO UPDATE SET
                lorebook_id = excluded.lorebook_id,
                name = excluded.name,
                enabled = excluded.enabled,
                constant = excluded.constant,
                keys_json = excluded.keys_json,
                secondary_keys_json = excluded.secondary_keys_json,
                selective_logic = excluded.selective_logic,
                regex_pattern = excluded.regex_pattern,
                case_sensitive = excluded.case_sensitive,
                match_whole_words = excluded.match_whole_words,
                exclude_recursion = excluded.exclude_recursion,
                prevent_further_recursion = excluded.prevent_further_recursion,
                scan_depth_override = excluded.scan_depth_override,
                priority = excluded.priority,
                insertion_order = excluded.insertion_order,
                position_json = excluded.position_json,
                content = excluded.content,
                updated_at = excluded.updated_at;",
            params![
                entry.id,
                entry.lorebook_id,
                entry.name,
                if entry.enabled { 1 } else { 0 },
                if entry.constant { 1 } else { 0 },
                keys_json,
                secondary_keys_json,
                selective_logic_json,
                entry.regex_pattern,
                if entry.case_sensitive { 1 } else { 0 },
                if entry.match_whole_words { 1 } else { 0 },
                if entry.exclude_recursion { 1 } else { 0 },
                if entry.prevent_further_recursion { 1 } else { 0 },
                entry.scan_depth_override.map(|v| v as i64),
                entry.priority,
                entry.insertion_order,
                position_json,
                entry.content,
                now,
                now
            ],
        )?;

        // Bump parent lorebook updated_at
        let _ = conn.execute(
            "UPDATE lorebooks SET updated_at = ?1 WHERE id = ?2;",
            params![now, entry.lorebook_id],
        );

        Ok(())
    }

    /// Delete lorebook entry
    pub fn delete_lorebook_entry(conn: &Connection, id: &str) -> SqlResult<()> {
        conn.execute("DELETE FROM lorebook_entries_v2 WHERE id = ?1;", params![id])?;
        Ok(())
    }

    /// Attach lorebook to character
    pub fn attach_lorebook_to_character(conn: &Connection, character_id: &str, lorebook_id: &str) -> SqlResult<()> {
        conn.execute(
            "INSERT OR IGNORE INTO character_lorebooks (character_id, lorebook_id) VALUES (?1, ?2);",
            params![character_id, lorebook_id],
        )?;
        Ok(())
    }

    /// Detach lorebook from character
    pub fn detach_lorebook_from_character(conn: &Connection, character_id: &str, lorebook_id: &str) -> SqlResult<()> {
        conn.execute(
            "DELETE FROM character_lorebooks WHERE character_id = ?1 AND lorebook_id = ?2;",
            params![character_id, lorebook_id],
        )?;
        Ok(())
    }

    /// Get all lorebooks attached to a character
    pub fn get_character_lorebooks(conn: &Connection, character_id: &str) -> SqlResult<Vec<Lorebook>> {
        let mut stmt = conn.prepare(
            "SELECT l.id, l.name, l.description, COALESCE(e.cnt, 0) as entry_count, l.created_at, l.updated_at
             FROM character_lorebooks cl
             INNER JOIN lorebooks l ON cl.lorebook_id = l.id
             LEFT JOIN (
                 SELECT lorebook_id, COUNT(*) as cnt
                 FROM lorebook_entries_v2
                 GROUP BY lorebook_id
             ) e ON l.id = e.lorebook_id
             WHERE cl.character_id = ?1
             ORDER BY l.name ASC;"
        )?;

        let rows = stmt.query_map(params![character_id], |row| {
            let id: String = row.get(0)?;
            let name: String = row.get(1)?;
            let description: String = row.get(2)?;
            let entry_count: i64 = row.get(3)?;
            let created_at: i64 = row.get(4)?;
            let updated_at: i64 = row.get(5)?;

            Ok(Lorebook {
                id,
                name,
                description,
                entry_count: usize::try_from(entry_count).unwrap_or(0),
                created_at,
                updated_at,
            })
        })?;

        let mut list = Vec::new();
        for r in rows {
            list.push(r?);
        }
        Ok(list)
    }

    /// Get all active lorebook entries from all lorebooks attached to a character
    pub fn get_character_lorebook_entries(conn: &Connection, character_id: &str) -> SqlResult<Vec<LorebookEntry>> {
        let mut stmt = conn.prepare(
            "SELECT e.id, e.lorebook_id, e.name, e.enabled, e.constant, e.keys_json, e.secondary_keys_json,
                    e.selective_logic, e.regex_pattern, e.case_sensitive, e.match_whole_words,
                    e.exclude_recursion, e.prevent_further_recursion, e.scan_depth_override,
                    e.priority, e.insertion_order, e.position_json, e.content
             FROM character_lorebooks cl
             INNER JOIN lorebook_entries_v2 e ON cl.lorebook_id = e.lorebook_id
             WHERE cl.character_id = ?1 AND e.enabled = 1
             ORDER BY e.priority DESC, e.insertion_order ASC;"
        )?;

        let rows = stmt.query_map(params![character_id], Self::map_lorebook_entry_row)?;
        let mut list = Vec::new();
        for r in rows {
            list.push(r?);
        }
        Ok(list)
    }

    /// Retrieve CoreMemory snapshot at or before a specific turn index (for deterministic rewinds)
    pub fn get_core_memory_snapshot_at_turn(
        conn: &Connection,
        session_id: &str,
        turn_index: u32,
    ) -> SqlResult<Option<CoreMemoryState>> {
        let user_name = Self::lookup_session_user_name(conn, session_id);
        let mut stmt = conn.prepare(
            "SELECT id, session_id, turn_index, current_mood, current_scene_location,
                    hidden_character_goal, COALESCE(character_attire, ''), COALESCE(user_attire, ''),
                    valence, arousal, tension, trust_score, intimacy_stage,
                    known_user_secrets, active_promises,
                    COALESCE(garment_slots_json, '[]'), COALESCE(user_slots_json, '[]'),
                    COALESCE(character_posture, 'Unspecified'), COALESCE(user_posture, 'Unspecified')
             FROM core_memory_snapshots
             WHERE session_id = ?1 AND turn_index <= ?2
             ORDER BY turn_index DESC, created_at DESC
             LIMIT 1;"
        )?;

        let mut rows = stmt.query(params![session_id, turn_index])?;
        if let Some(row) = rows.next()? {
            Ok(Some(Self::map_core_memory_row(row, &user_name)?))
        } else {
            Ok(None)
        }
    }

    /// Roll back a session to a target turn atomically: removes turns > target_turn and snapshots > target_turn
    pub fn rollback_session_to_turn(conn: &Connection, session_id: &str, target_turn: u32) -> SqlResult<()> {
        let tx = conn.unchecked_transaction()?;
        tx.execute(
            "DELETE FROM messages WHERE session_id = ?1 AND turn_index > ?2;",
            params![session_id, target_turn],
        )?;
        tx.execute(
            "DELETE FROM core_memory_snapshots WHERE session_id = ?1 AND turn_index > ?2;",
            params![session_id, target_turn],
        )?;
        tx.execute(
            "DELETE FROM episodic_memories WHERE session_id = ?1 AND created_at_turn > ?2;",
            params![session_id, target_turn],
        )?;
        tx.commit()?;
        Ok(())
    }

    // ========================================================================
    // MULTI-PERSONA MANAGEMENT
    // ========================================================================

    fn map_persona_row(row: &rusqlite::Row<'_>) -> SqlResult<UserPersona> {
        let id: String = row.get(0)?;
        let name: String = row.get(1)?;
        let raw_avatar: Option<String> = row.get(2)?;
        let gender_identity: String = row.get(3)?;
        let pronouns: String = row.get(4)?;
        let age: String = row.get(5)?;
        let physical_appearance: String = row.get(6)?;
        let default_clothing_raw: String = row.get(7)?;
        let personality_traits_raw: String = row.get(8)?;
        let backstory: String = row.get(9)?;
        let speech_style: String = row.get(10)?;
        let is_default_int: i64 = row.get(11)?;
        let created_at: i64 = row.get(12)?;
        let updated_at: i64 = row.get(13)?;

        let default_clothing: Vec<String> = serde_json::from_str(&default_clothing_raw).unwrap_or_default();
        let personality_traits: Vec<String> = serde_json::from_str(&personality_traits_raw).unwrap_or_default();
        let avatar_path = Database::resolve_avatar_to_data_url(raw_avatar.as_deref());

        Ok(UserPersona {
            id,
            name,
            avatar_path,
            gender_identity,
            pronouns,
            age,
            physical_appearance,
            default_clothing,
            personality_traits,
            backstory,
            speech_style,
            is_default: is_default_int != 0,
            created_at,
            updated_at,
        })
    }

    /// Fetch all user personas ordered by is_default DESC, updated_at DESC
    pub fn get_all_personas(conn: &Connection) -> SqlResult<Vec<UserPersona>> {
        let mut stmt = conn.prepare(
            "SELECT id, name, avatar_path, gender_identity, pronouns, age,
                    physical_appearance, default_clothing_json, personality_traits_json,
                    backstory, speech_style, is_default, created_at, updated_at
             FROM user_personas
             ORDER BY is_default DESC, updated_at DESC;"
        )?;

        let rows = stmt.query_map([], Self::map_persona_row)?;
        let mut list = Vec::new();
        for r in rows {
            if let Ok(p) = r {
                list.push(p);
            }
        }
        Ok(list)
    }

    /// Fetch a single user persona by ID
    pub fn get_persona_by_id(conn: &Connection, id: &str) -> SqlResult<Option<UserPersona>> {
        let mut stmt = conn.prepare(
            "SELECT id, name, avatar_path, gender_identity, pronouns, age,
                    physical_appearance, default_clothing_json, personality_traits_json,
                    backstory, speech_style, is_default, created_at, updated_at
             FROM user_personas
             WHERE id = ?1;"
        )?;

        let mut rows = stmt.query_map(params![id], Self::map_persona_row)?;
        if let Some(r) = rows.next() {
            Ok(Some(r?))
        } else {
            Ok(None)
        }
    }

    /// Upsert user persona atomically
    pub fn upsert_persona(conn: &Connection, persona: &UserPersona) -> SqlResult<()> {
        let tx = conn.unchecked_transaction()?;
        let now = chrono::Utc::now().timestamp_millis();
        let default_clothing_json = serde_json::to_string(&persona.default_clothing).unwrap_or_else(|_| "[]".to_string());
        let personality_traits_json = serde_json::to_string(&persona.personality_traits).unwrap_or_else(|_| "[]".to_string());
        let is_def = if persona.is_default { 1 } else { 0 };

        if persona.is_default {
            tx.execute("UPDATE user_personas SET is_default = 0 WHERE id != ?1;", params![persona.id])?;
        }

        tx.execute(
            "INSERT INTO user_personas (
                id, name, avatar_path, gender_identity, pronouns, age,
                physical_appearance, default_clothing_json, personality_traits_json,
                backstory, speech_style, is_default, created_at, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
            ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                avatar_path = excluded.avatar_path,
                gender_identity = excluded.gender_identity,
                pronouns = excluded.pronouns,
                age = excluded.age,
                physical_appearance = excluded.physical_appearance,
                default_clothing_json = excluded.default_clothing_json,
                personality_traits_json = excluded.personality_traits_json,
                backstory = excluded.backstory,
                speech_style = excluded.speech_style,
                is_default = excluded.is_default,
                updated_at = excluded.updated_at;",
            params![
                persona.id,
                persona.name,
                persona.avatar_path,
                persona.gender_identity,
                persona.pronouns,
                persona.age,
                persona.physical_appearance,
                default_clothing_json,
                personality_traits_json,
                persona.backstory,
                persona.speech_style,
                is_def,
                if persona.created_at > 0 { persona.created_at } else { now },
                now
            ],
        )?;

        tx.commit()?;
        Ok(())
    }

    /// Delete user persona by ID atomically
    pub fn delete_persona(conn: &Connection, id: &str) -> SqlResult<()> {
        let tx = conn.unchecked_transaction()?;
        tx.execute("DELETE FROM user_personas WHERE id = ?1;", params![id])?;
        tx.execute("DELETE FROM character_personas WHERE persona_id = ?1;", params![id])?;
        tx.execute("UPDATE sessions SET persona_id = NULL WHERE persona_id = ?1;", params![id])?;
        tx.commit()?;
        Ok(())
    }

    /// Set a persona as the global default atomically (no-op error if persona doesn't exist)
    pub fn set_default_persona(conn: &Connection, id: &str) -> SqlResult<()> {
        let tx = conn.unchecked_transaction()?;
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM user_personas WHERE id = ?1);",
            params![id],
            |r| r.get(0),
        )?;
        if !exists {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        tx.execute("UPDATE user_personas SET is_default = 0;", [])?;
        tx.execute("UPDATE user_personas SET is_default = 1 WHERE id = ?1;", params![id])?;
        tx.commit()?;
        Ok(())
    }

    /// Bind a persona to a character
    pub fn bind_persona_to_character(conn: &Connection, character_id: &str, persona_id: &str) -> SqlResult<()> {
        let now = chrono::Utc::now().timestamp_millis();
        conn.execute(
            "INSERT INTO character_personas (character_id, persona_id, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(character_id) DO UPDATE SET persona_id = excluded.persona_id, updated_at = excluded.updated_at;",
            params![character_id, persona_id, now],
        )?;
        Ok(())
    }

    /// Unbind persona from a character
    pub fn unbind_persona_from_character(conn: &Connection, character_id: &str) -> SqlResult<()> {
        conn.execute("DELETE FROM character_personas WHERE character_id = ?1;", params![character_id])?;
        Ok(())
    }

    /// Get persona_id bound to character
    pub fn get_character_bound_persona(conn: &Connection, character_id: &str) -> SqlResult<Option<String>> {
        let mut stmt = conn.prepare("SELECT persona_id FROM character_personas WHERE character_id = ?1;")?;
        let mut rows = stmt.query_map(params![character_id], |row| row.get(0))?;
        if let Some(r) = rows.next() {
            Ok(Some(r?))
        } else {
            Ok(None)
        }
    }

    /// Set persona for a specific session
    pub fn set_session_persona(conn: &Connection, session_id: &str, persona_id: &str) -> SqlResult<()> {
        let p_name: Option<String> = conn
            .query_row(
                "SELECT name FROM user_personas WHERE id = ?1;",
                params![persona_id],
                |r| r.get(0),
            )
            .ok();
        if let Some(name) = p_name {
            conn.execute(
                "UPDATE sessions SET persona_id = ?1, user_name = ?2 WHERE id = ?3;",
                params![persona_id, name, session_id],
            )?;
        } else {
            conn.execute(
                "UPDATE sessions SET persona_id = ?1 WHERE id = ?2;",
                params![persona_id, session_id],
            )?;
        }
        Ok(())
    }

    /// Resolve active persona with hierarchical fallback:
    /// 1. Session persona_id (if session_id provided)
    /// 2. Character bound persona_id (if character_id provided)
    /// 3. Global default persona (is_default = 1)
    /// 4. First available persona
    pub fn resolve_active_persona(
        conn: &Connection,
        character_id: Option<&str>,
        session_id: Option<&str>,
    ) -> SqlResult<Option<UserPersona>> {
        // 1. Check session
        if let Some(sid) = session_id {
            if let Ok(pid) = conn.query_row(
                "SELECT persona_id FROM sessions WHERE id = ?1 AND persona_id IS NOT NULL AND persona_id != '';",
                params![sid],
                |r| r.get::<_, String>(0),
            ) {
                if let Ok(Some(persona)) = Self::get_persona_by_id(conn, &pid) {
                    return Ok(Some(persona));
                }
            }
        }

        // 2. Check character binding
        if let Some(cid) = character_id {
            if let Ok(Some(pid)) = Self::get_character_bound_persona(conn, cid) {
                if let Ok(Some(persona)) = Self::get_persona_by_id(conn, &pid) {
                    return Ok(Some(persona));
                }
            }
        }

        // 3. Check default persona
        let mut default_stmt = conn.prepare("SELECT id FROM user_personas WHERE is_default = 1 LIMIT 1;")?;
        let mut default_rows = default_stmt.query_map([], |r| r.get::<_, String>(0))?;
        if let Some(r) = default_rows.next() {
            let pid = r?;
            if let Ok(Some(persona)) = Self::get_persona_by_id(conn, &pid) {
                return Ok(Some(persona));
            }
        }

        // 4. First available persona
        let mut first_stmt = conn.prepare("SELECT id FROM user_personas ORDER BY updated_at DESC LIMIT 1;")?;
        let mut first_rows = first_stmt.query_map([], |r| r.get::<_, String>(0))?;
        if let Some(r) = first_rows.next() {
            let pid = r?;
            if let Ok(Some(persona)) = Self::get_persona_by_id(conn, &pid) {
                return Ok(Some(persona));
            }
        }

        Ok(None)
    }

}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::wardrobe_fsm::GarmentSlot;

    fn temp_db_path(label: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("ore_db_test_{}_{}", label, Uuid::new_v4()));
        let _ = std::fs::create_dir_all(&dir);
        dir.join("test.db")
    }

    #[test]
    fn test_pool_integrity_and_backup() {
        let db_path = temp_db_path("pool_backup");
        let pool = Database::create_pool(&db_path).expect("pool should initialize");
        let conn = pool.get().expect("pooled conn");
        assert!(Database::verify_integrity(&conn).unwrap());

        let char_id = Uuid::new_v4();
        let mut card = CharacterCardData::default();
        card.name = "Lyra".to_string();
        card.description = "Archivist".to_string();
        Database::upsert_character(&conn, char_id, &card).unwrap();

        let backup_path = db_path.with_file_name("backup_test.db");
        Database::backup_to_file(&conn, &backup_path).unwrap();

        let backup_conn = Database::init_connection(&backup_path).unwrap();
        assert!(Database::verify_integrity(&backup_conn).unwrap());
        let loaded = Database::get_character_by_id(&backup_conn, &char_id.to_string()).unwrap();
        assert_eq!(loaded.unwrap().name, "Lyra");

        let _ = std::fs::remove_dir_all(db_path.parent().unwrap());
    }

    #[test]
    fn test_corrupt_db_quarantine_and_recovery() {
        let db_path = temp_db_path("corrupt_recovery");
        std::fs::write(&db_path, b"NOT A VALID SQLITE FILE 1234567890").unwrap();

        let pool = Database::create_pool(&db_path).expect("pool should recover from corrupt file");
        let conn = pool.get().unwrap();
        assert!(Database::verify_integrity(&conn).unwrap());

        let quarantined = std::fs::read_dir(db_path.parent().unwrap())
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().contains(".corrupt."));
        assert!(quarantined, "Corrupt DB should be quarantined instead of deleted");

        let _ = std::fs::remove_dir_all(db_path.parent().unwrap());
    }

    #[test]
    fn test_delete_character_cascades_all_tables() {
        let db_path = temp_db_path("delete_cascade");
        let conn = Database::init_connection(&db_path).unwrap();

        let char_id = Uuid::new_v4();
        let sess_id = Uuid::new_v4();
        let msg_id = Uuid::new_v4();
        let mut card = CharacterCardData::default();
        card.name = "CascadeTest".to_string();
        Database::upsert_character(&conn, char_id, &card).unwrap();
        Database::create_session(&conn, sess_id, &char_id.to_string(), "Tester", None, "Chat").unwrap();
        Database::insert_message(&conn, msg_id, sess_id, None, "user", None, "Hello", 1, 0).unwrap();

        let mut core = CoreMemoryState::default();
        core.session_id = sess_id;
        core.turn_index = 1;
        Database::save_core_memory_snapshot(&conn, Uuid::new_v4(), &core, msg_id).unwrap();

        let ep = EpisodicMemoryRecord {
            id: Uuid::new_v4(),
            session_id: sess_id,
            category: MemoryCategory::Episodic,
            summary_text: "Tester greeted CascadeTest.".to_string(),
            subject_predicate_tag: "greeting".to_string(),
            embedding: vec![0.1; 384],
            created_at_turn: 1,
            last_recalled_turn: 1,
            recall_count: 0,
            emotional_arousal: 0.2,
            supersession_factor: 1.0,
            superseded_by: None,
            is_archived: false,
            created_at: 1000,
        };
        Database::upsert_episodic_memory(&conn, &ep).unwrap();
        Database::bind_persona_to_character(&conn, &char_id.to_string(), "default-user-persona").unwrap();
        Database::attach_lorebook_to_character(&conn, &char_id.to_string(), "lb-1").unwrap();

        Database::delete_character(&conn, &char_id.to_string()).unwrap();

        let count_rows = |table: &str| -> i64 {
            conn.query_row(&format!("SELECT count(*) FROM {};", table), [], |r| r.get(0)).unwrap()
        };
        assert_eq!(count_rows("characters"), 0);
        assert_eq!(count_rows("sessions"), 0);
        assert_eq!(count_rows("messages"), 0);
        assert_eq!(count_rows("core_memory_snapshots"), 0);
        assert_eq!(count_rows("episodic_memories"), 0);
        assert_eq!(count_rows("character_personas"), 0);
        assert_eq!(count_rows("character_lorebooks"), 0);

        let tombstoned: i64 = conn
            .query_row(
                "SELECT count(*) FROM deleted_characters WHERE id = ?1;",
                params![char_id.to_string()],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(tombstoned, 1);

        let _ = std::fs::remove_dir_all(db_path.parent().unwrap());
    }

    #[test]
    fn test_branch_session_preserves_tree_and_snapshots() {
        let db_path = temp_db_path("branch");
        let conn = Database::init_connection(&db_path).unwrap();

        let char_id = Uuid::new_v4();
        let sess_id = Uuid::new_v4();
        let mut card = CharacterCardData::default();
        card.name = "BranchChar".to_string();
        Database::upsert_character(&conn, char_id, &card).unwrap();
        Database::create_session(
            &conn,
            sess_id,
            &char_id.to_string(),
            "Aria",
            Some("default-user-persona"),
            "Main",
        )
        .unwrap();

        let u1 = Uuid::new_v4();
        let a1 = Uuid::new_v4();
        let u2 = Uuid::new_v4();
        let a2 = Uuid::new_v4();
        Database::insert_message(&conn, u1, sess_id, None, "user", None, "Turn 1 user", 1, 0).unwrap();
        Database::insert_message(&conn, a1, sess_id, Some(u1), "assistant", Some("t1"), "Turn 1 asst", 1, 0).unwrap();
        Database::insert_message(&conn, u2, sess_id, Some(a1), "user", None, "Turn 2 user", 2, 0).unwrap();
        Database::insert_message(&conn, a2, sess_id, Some(u2), "assistant", Some("t2"), "Turn 2 asst", 2, 0).unwrap();

        let mut core1 = CoreMemoryState::default();
        core1.session_id = sess_id;
        core1.turn_index = 1;
        core1.current_mood = "Happy".to_string();
        core1.garment_slots = GarmentSlot::from_list(&["Blue coat".to_string()], "");
        Database::save_core_memory_snapshot(&conn, Uuid::new_v4(), &core1, a1).unwrap();

        let mut core2 = core1.clone();
        core2.turn_index = 2;
        core2.current_mood = "Suspicious".to_string();
        Database::save_core_memory_snapshot(&conn, Uuid::new_v4(), &core2, a2).unwrap();

        let new_sess_id = Uuid::new_v4();
        let summary = Database::branch_session(
            &conn,
            &sess_id.to_string(),
            new_sess_id,
            &char_id.to_string(),
            "Aria",
            1,
            "Fork at 1",
        )
        .unwrap();

        assert_eq!(summary.message_count, 2);
        assert_eq!(summary.persona_id.as_deref(), Some("default-user-persona"));

        let loaded_msgs = Database::load_session_messages(&conn, &new_sess_id.to_string()).unwrap();
        assert_eq!(loaded_msgs.len(), 2);
        assert_eq!(loaded_msgs[0].role, "user");
        assert_eq!(loaded_msgs[1].role, "assistant");

        let restored_snap = Database::get_latest_core_memory_snapshot(&conn, &new_sess_id.to_string())
            .unwrap()
            .unwrap();
        assert_eq!(restored_snap.turn_index, 1);
        assert_eq!(restored_snap.current_mood, "Happy");
        assert_eq!(restored_snap.user_name, "Aria");

        let _ = std::fs::remove_dir_all(db_path.parent().unwrap());
    }

    #[test]
    fn test_load_session_messages_groups_swipes_and_orders_roles() {
        let db_path = temp_db_path("swipe_order");
        let conn = Database::init_connection(&db_path).unwrap();

        let sess_id = Uuid::new_v4();
        Database::create_session(&conn, sess_id, "char-1", "User", None, "Chat").unwrap();

        // Insert assistant swipe 0 with an earlier timestamp than user message at same turn_index
        conn.execute(
            "INSERT INTO messages (id, session_id, parent_id, role, thought_raw, dialogue_text, turn_index, swipe_index, created_at)
             VALUES (?1, ?2, NULL, 'assistant', 't0', 'Reply 0', 1, 0, 100);",
            params![Uuid::new_v4().to_string(), sess_id.to_string()],
        ).unwrap();
        conn.execute(
            "INSERT INTO messages (id, session_id, parent_id, role, thought_raw, dialogue_text, turn_index, swipe_index, created_at)
             VALUES (?1, ?2, NULL, 'user', NULL, 'Prompt 1', 1, 0, 200);",
            params![Uuid::new_v4().to_string(), sess_id.to_string()],
        ).unwrap();
        conn.execute(
            "INSERT INTO messages (id, session_id, parent_id, role, thought_raw, dialogue_text, turn_index, swipe_index, created_at)
             VALUES (?1, ?2, NULL, 'assistant', 't1', 'Reply 1', 1, 1, 300);",
            params![Uuid::new_v4().to_string(), sess_id.to_string()],
        ).unwrap();

        let msgs = Database::load_session_messages(&conn, &sess_id.to_string()).unwrap();
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0].role, "user");
        assert_eq!(msgs[0].dialogue, "Prompt 1");
        assert_eq!(msgs[1].role, "assistant");
        assert_eq!(msgs[1].swipes, vec!["Reply 0", "Reply 1"]);
        assert_eq!(msgs[1].current_swipe, 1);

        let _ = std::fs::remove_dir_all(db_path.parent().unwrap());
    }

    #[test]
    fn test_set_default_persona_rejects_missing_id_atomically() {
        let db_path = temp_db_path("persona_default");
        let conn = Database::init_connection(&db_path).unwrap();

        let err = Database::set_default_persona(&conn, "non-existent-id");
        assert!(err.is_err());

        // Original default persona must remain default
        let default_p = Database::resolve_active_persona(&conn, None, None).unwrap().unwrap();
        assert_eq!(default_p.id, "default-user-persona");
        assert!(default_p.is_default);

        let _ = std::fs::remove_dir_all(db_path.parent().unwrap());
    }
}
