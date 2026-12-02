use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NormalizedCharacterCard {
    pub id: String,
    pub name: String,
    pub creator: String,
    pub description: String,
    pub personality: String,
    pub scenario: String,
    pub first_message: String,
    pub alternate_greetings: Vec<String>,
    pub example_dialogue: String,
    pub system_prompt: String,
    pub tags: Vec<String>,
    pub is_nsfw: bool,
    pub source_format: String, // "tavern_png_v2" | "tavern_json_v2" | "remote_json"
}

pub struct NativeCardIngestor;

impl NativeCardIngestor {
    /// Extracts Character Card V2 / V3 JSON embedded inside a TavernPNG (`tEXt`, `zTXt`, or `iTXt` chunk).
    pub fn extract_from_png_bytes(png_bytes: &[u8]) -> Result<NormalizedCharacterCard, String> {
        const PNG_SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
        if png_bytes.len() < 8 || &png_bytes[0..8] != PNG_SIG {
            return Err("Invalid PNG signature".to_string());
        }

        let decoded = crate::cards::parser::extract_png_card_json_bytes(png_bytes)?;
        let json_val: Value = serde_json::from_slice(&decoded)
            .map_err(|e| format!("JSON decode error: {}", e))?;
        Self::normalize_json_card(&json_val, "tavern_png_v2")
    }

    /// Normalizes Character Card V1, V2 (`data` wrapper), and V3 schemas into a single struct.
    pub fn normalize_json_card(root: &Value, source_hint: &str) -> Result<NormalizedCharacterCard, String> {
        let data = root.get("data").filter(|v| v.is_object()).unwrap_or(root);

        let pick_str = |keys: &[&str]| -> String {
            for k in keys {
                if let Some(s) = data.get(*k).and_then(|v| v.as_str()) {
                    let clean = s.replace('\0', "");
                    if !clean.trim().is_empty() {
                        return clean.trim().to_string();
                    }
                }
                if let Some(s) = root.get(*k).and_then(|v| v.as_str()) {
                    let clean = s.replace('\0', "");
                    if !clean.trim().is_empty() {
                        return clean.trim().to_string();
                    }
                }
            }
            String::new()
        };

        let name = pick_str(&["name", "char_name", "character_name"]);
        if name.is_empty() {
            return Err("Character card JSON is missing required 'name' field".to_string());
        }

        let alt_greetings: Vec<String> = data
            .get("alternate_greetings")
            .or_else(|| root.get("alternate_greetings"))
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| item.as_str().map(|s| s.replace('\0', "").trim().to_string()))
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();

        let tags: Vec<String> = data
            .get("tags")
            .or_else(|| root.get("tags"))
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| {
                        item.as_str()
                            .map(|s| s.replace('\0', "").trim().to_string())
                            .or_else(|| item.get("name").and_then(|n| n.as_str()).map(|s| s.replace('\0', "").trim().to_string()))
                    })
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();

        let is_nsfw = data
            .get("is_nsfw")
            .or_else(|| root.get("is_nsfw"))
            .or_else(|| root.get("nsfw"))
            .and_then(|v| v.as_bool())
            .unwrap_or(true);

        Ok(NormalizedCharacterCard {
            id: pick_str(&["id", "character_id"]).into_non_empty_or_uuid(),
            name,
            creator: pick_str(&["creator", "creator_name", "author"]),
            description: pick_str(&["description", "char_persona", "bio"]),
            personality: pick_str(&["personality", "mind"]),
            scenario: pick_str(&["scenario", "world_scenario", "setting"]),
            first_message: pick_str(&["first_mes", "first_message", "init_message", "greeting"]),
            alternate_greetings: alt_greetings,
            example_dialogue: pick_str(&["mes_example", "example_dialogue", "example_dialogs"]),
            system_prompt: pick_str(&["system_prompt", "post_history_instructions"]),
            tags,
            is_nsfw,
            source_format: source_hint.to_string(),
        })
    }
}

pub trait NonEmptyOrUuid {
    fn into_non_empty_or_uuid(self) -> String;
}

impl NonEmptyOrUuid for String {
    fn into_non_empty_or_uuid(self) -> String {
        if self.trim().is_empty() {
            uuid::Uuid::new_v4().to_string()
        } else {
            self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};

    #[test]
    fn test_extract_from_png_and_normalize_v1_v2() {
        let json_payload = r#"{"spec":"chara_card_v2","data":{"name":"Lyra","creator":"Author","description":"Bard\u0000","tags":[{"name":"Music"}],"alternate_greetings":["Hey there!"]}}"#;
        let b64 = BASE64.encode(json_payload.as_bytes());
        let mut png_bytes = Vec::new();
        let mut enc = png::Encoder::new(&mut png_bytes, 1, 1);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.add_itxt_chunk("ccv3".to_string(), b64).unwrap();
        let mut w = enc.write_header().unwrap();
        w.write_image_data(&[0, 0, 0, 255]).unwrap();
        drop(w);

        let card = NativeCardIngestor::extract_from_png_bytes(&png_bytes).expect("Should ingest iTXt ccv3");
        assert_eq!(card.name, "Lyra");
        assert_eq!(card.description, "Bard");
        assert_eq!(card.tags, vec!["Music"]);
        assert_eq!(card.alternate_greetings, vec!["Hey there!"]);

        assert!(NativeCardIngestor::extract_from_png_bytes(b"bad").is_err());
    }
}
