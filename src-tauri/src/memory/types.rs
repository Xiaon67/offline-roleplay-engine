use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum MemoryCategory {
    Transient = 0, // Mood shifts, current room/clothing (fast decay: lambda = 0.065)
    Episodic = 1,  // Shared scenes, quests, arguments (medium decay: lambda = 0.008)
    Milestone = 2, // Confessions, secrets, permanent lore (near-zero decay: lambda = 0.0004)
}

impl From<u8> for MemoryCategory {
    fn from(v: u8) -> Self {
        match v {
            0 => MemoryCategory::Transient,
            1 => MemoryCategory::Episodic,
            2 => MemoryCategory::Milestone,
            _ => MemoryCategory::Episodic,
        }
    }
}

fn default_posture() -> String {
    "Unspecified".to_string()
}

/// Letta Core Memory Working State (live in-RAM working context)
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CoreMemoryState {
    pub session_id: Uuid,
    pub turn_index: u32,
    // Persona working block
    pub current_mood: String,
    pub current_scene_location: String,
    #[serde(default = "default_posture")]
    pub character_posture: String,
    #[serde(default = "default_posture")]
    pub user_posture: String,
    pub hidden_character_goal: String,
    pub character_attire: String,
    pub user_attire: String,
    #[serde(default)]
    pub garment_slots: Vec<crate::memory::wardrobe_fsm::GarmentSlot>,
    #[serde(default)]
    pub user_garment_slots: Vec<crate::memory::wardrobe_fsm::GarmentSlot>,
    pub valence: f32, // -1.0 to +1.0
    pub arousal: f32, // 0.0 to 1.0
    pub tension: f32, // 0.0 to 1.0
    // Human working block
    pub user_name: String,
    pub trust_score: f32,       // -100.0 (Hostile) to +100.0 (Devoted)
    pub intimacy_stage: String,  // e.g. "Acquaintance", "Confidant", "Bonded"
    pub known_user_secrets: Vec<String>,
    pub active_promises: Vec<String>,
}

impl Default for CoreMemoryState {
    fn default() -> Self {
        Self {
            session_id: Uuid::nil(),
            turn_index: 0,
            current_mood: "Neutral".to_string(),
            current_scene_location: "Starting Point".to_string(),
            character_posture: "Unspecified".to_string(),
            user_posture: "Unspecified".to_string(),
            hidden_character_goal: "Observe and understand".to_string(),
            character_attire: String::new(),
            user_attire: String::new(),
            garment_slots: Vec::new(),
            user_garment_slots: Vec::new(),
            valence: 0.0,
            arousal: 0.0,
            tension: 0.0,
            user_name: "User".to_string(),
            trust_score: 0.0,
            intimacy_stage: "Acquaintance".to_string(),
            known_user_secrets: Vec::new(),
            active_promises: Vec::new(),
        }
    }
}

/// Persistent episodic memory record with decay and supersession metrics
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EpisodicMemoryRecord {
    pub id: Uuid,
    pub session_id: Uuid,
    pub category: MemoryCategory,
    pub summary_text: String,
    pub subject_predicate_tag: String, // e.g. "user:promise_crystal"
    pub embedding: Vec<f32>,           // 384-dimensional vector
    pub created_at_turn: u32,
    pub last_recalled_turn: u32,
    pub recall_count: u32,
    pub emotional_arousal: f32,   // [0.0, 1.0]
    pub supersession_factor: f32, // 1.0 active, 0.15 if superseded
    pub superseded_by: Option<Uuid>,
    pub is_archived: bool,
    pub created_at: i64,
}

/// Parsed from the `<thought>` block's MEMORY_OP line
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtractedMemoryOp {
    None,
    SaveEpisodic(String),
    SaveMilestone(String),
}

/// Parsed from the `<thought>` block's STATE_PATCH line
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ExtractedStatePatch {
    pub mood: Option<String>,
    pub trust_delta: Option<f32>,
    pub scene: Option<String>,
    pub character_posture: Option<String>,
    pub user_posture: Option<String>,
    pub character_attire: Option<String>,
    pub user_attire: Option<String>,
}
