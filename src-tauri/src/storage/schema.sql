-- ============================================================================
-- SQLITE WAL SCHEMA FOR OFFLINE ROLEPLAY ENGINE
-- ============================================================================

PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA foreign_keys = OFF;
PRAGMA busy_timeout = 5000;

-- 1. Character Cards (TavernCard V2 / JSON)
CREATE TABLE IF NOT EXISTS characters (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    personality TEXT NOT NULL DEFAULT '',
    scenario TEXT NOT NULL DEFAULT '',
    first_mes TEXT NOT NULL DEFAULT '',
    mes_example TEXT NOT NULL DEFAULT '',
    system_prompt TEXT,
    post_history_instructions TEXT,
    creator_notes TEXT,
    avatar_path TEXT,
    created_at INTEGER NOT NULL
);

-- 2. Sessions (Individual roleplay timelines per character)
CREATE TABLE IF NOT EXISTS sessions (
    id TEXT PRIMARY KEY,
    character_id TEXT NOT NULL DEFAULT '',
    user_name TEXT NOT NULL DEFAULT 'User',
    persona_id TEXT,
    title TEXT NOT NULL DEFAULT 'New Story',
    active_message_id TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

-- 3. Messages (Tree structure supporting swipes and alternate branches)
CREATE TABLE IF NOT EXISTS messages (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL DEFAULT '',
    parent_id TEXT,
    role TEXT NOT NULL,
    thought_raw TEXT,
    dialogue_text TEXT NOT NULL,
    turn_index INTEGER NOT NULL,
    swipe_index INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_messages_session ON messages(session_id, turn_index);
CREATE INDEX IF NOT EXISTS idx_messages_session_turn_swipe ON messages(session_id, turn_index, role, swipe_index);
CREATE INDEX IF NOT EXISTS idx_messages_parent ON messages(parent_id);
CREATE INDEX IF NOT EXISTS idx_sessions_character ON sessions(character_id, updated_at DESC);

-- 4. Letta Core Memory Working State (Snapshot per turn / message)
CREATE TABLE IF NOT EXISTS core_memory_snapshots (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL DEFAULT '',
    turn_index INTEGER NOT NULL,
    message_id TEXT NOT NULL DEFAULT '',
    current_mood TEXT NOT NULL DEFAULT 'Neutral',
    current_scene_location TEXT NOT NULL DEFAULT 'Unknown',
    hidden_character_goal TEXT NOT NULL DEFAULT '',
    character_attire TEXT NOT NULL DEFAULT '',
    user_attire TEXT NOT NULL DEFAULT '',
    valence REAL NOT NULL DEFAULT 0.0,
    arousal REAL NOT NULL DEFAULT 0.0,
    tension REAL NOT NULL DEFAULT 0.0,
    trust_score REAL NOT NULL DEFAULT 0.0,
    intimacy_stage TEXT NOT NULL DEFAULT 'Acquaintance',
    known_user_secrets TEXT NOT NULL DEFAULT '[]',
    active_promises TEXT NOT NULL DEFAULT '[]',
    created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_core_mem_session ON core_memory_snapshots(session_id, turn_index DESC);

-- 5. Episodic Memories (Archival Recall with Decay and Supersession parameters)
CREATE TABLE IF NOT EXISTS episodic_memories (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL DEFAULT '',
    category INTEGER NOT NULL DEFAULT 1,
    summary_text TEXT NOT NULL,
    subject_predicate_tag TEXT NOT NULL DEFAULT '',
    created_at_turn INTEGER NOT NULL,
    last_recalled_turn INTEGER NOT NULL,
    recall_count INTEGER NOT NULL DEFAULT 0,
    emotional_arousal REAL NOT NULL DEFAULT 0.0,
    supersession_factor REAL NOT NULL DEFAULT 1.0,
    superseded_by TEXT,
    is_archived INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_episodic_session ON episodic_memories(session_id, is_archived);
CREATE INDEX IF NOT EXISTS idx_episodic_session_turn ON episodic_memories(session_id, created_at_turn);
CREATE INDEX IF NOT EXISTS idx_episodic_tag ON episodic_memories(session_id, subject_predicate_tag);

-- 6. Lorebooks (World Info Collections)
CREATE TABLE IF NOT EXISTS lorebooks (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

-- 7. Lorebook Entries (Keyword-triggered / constant world info units)
CREATE TABLE IF NOT EXISTS lorebook_entries_v2 (
    id TEXT PRIMARY KEY,
    lorebook_id TEXT NOT NULL DEFAULT '',
    name TEXT NOT NULL DEFAULT '',
    enabled INTEGER NOT NULL DEFAULT 1,
    constant INTEGER NOT NULL DEFAULT 0,
    keys_json TEXT NOT NULL DEFAULT '[]',
    secondary_keys_json TEXT NOT NULL DEFAULT '[]',
    selective_logic TEXT NOT NULL DEFAULT 'and_any',
    regex_pattern TEXT,
    case_sensitive INTEGER NOT NULL DEFAULT 0,
    match_whole_words INTEGER NOT NULL DEFAULT 0,
    exclude_recursion INTEGER NOT NULL DEFAULT 0,
    prevent_further_recursion INTEGER NOT NULL DEFAULT 0,
    scan_depth_override INTEGER,
    priority INTEGER NOT NULL DEFAULT 100,
    insertion_order INTEGER NOT NULL DEFAULT 100,
    position_json TEXT NOT NULL DEFAULT '"after_char_defs"',
    content TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_lorebook_entries_book ON lorebook_entries_v2(lorebook_id);

-- 8. Character to Lorebook Many-to-Many Attachment
CREATE TABLE IF NOT EXISTS character_lorebooks (
    character_id TEXT NOT NULL,
    lorebook_id TEXT NOT NULL,
    PRIMARY KEY (character_id, lorebook_id)
);

CREATE INDEX IF NOT EXISTS idx_char_lorebooks_char ON character_lorebooks(character_id);
CREATE INDEX IF NOT EXISTS idx_char_lorebooks_book ON character_lorebooks(lorebook_id);

-- 9. User Personas (Multi-Persona Management)
CREATE TABLE IF NOT EXISTS user_personas (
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
);

-- 10. Character-to-Persona Binding (Per-Character Custom Persona Binding)
CREATE TABLE IF NOT EXISTS character_personas (
    character_id TEXT PRIMARY KEY,
    persona_id TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_char_personas_persona ON character_personas(persona_id);

