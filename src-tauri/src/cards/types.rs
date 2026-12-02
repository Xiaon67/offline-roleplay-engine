use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// TavernCard V2 JSON Wrapper (Standard specification)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TavernCardV2Wrapper {
    pub spec: String,         // "chara_card_v2"
    pub spec_version: String, // "2.0"
    pub data: CharacterCardData,
}

/// Character Card core metadata compatible with TavernCard V2, V3, and SillyTavern JSON schemas
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CharacterCardData {
    pub name: String,
    pub description: String,
    pub personality: String,
    pub scenario: String,
    pub first_mes: String,
    pub mes_example: String,
    pub creator_notes: Option<String>,
    pub system_prompt: Option<String>,
    pub post_history_instructions: Option<String>,
    #[serde(default)]
    pub alternate_greetings: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub appearance: Option<String>,
    #[serde(default)]
    pub clothing: Option<String>,
    #[serde(default)]
    pub appearance_prose: Option<String>,
    #[serde(default)]
    pub wardrobe_prose: Option<String>,
    #[serde(default)]
    pub default_attire: Vec<String>,
    #[serde(default)]
    pub signature_features: Vec<String>,
    #[serde(default)]
    pub visual_source: Option<String>,
    #[serde(default)]
    pub avatar: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
    pub character_book: Option<CharacterLorebook>,
    #[serde(default)]
    pub extensions: HashMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CharacterLorebook {
    pub name: Option<String>,
    pub token_budget: Option<usize>,
    pub entries: Vec<LorebookEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LorebookEntry {
    pub keys: Vec<String>,
    pub content: String,
    pub enabled: bool,
    pub insertion_order: i32,
    pub case_sensitive: Option<bool>,
}
