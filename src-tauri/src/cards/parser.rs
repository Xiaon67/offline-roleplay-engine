use crate::cards::types::{CharacterCardData, CharacterLorebook, LorebookEntry, TavernCardV2Wrapper};
use base64::engine::general_purpose::{STANDARD as BASE64_STANDARD, STANDARD_NO_PAD as BASE64_NO_PAD};
use base64::Engine;
use std::io::Cursor;

/// Parse character card data from raw bytes (either JSON or PNG with tEXt/zTXt/iTXt chunks)
pub fn parse_character_card_bytes(bytes: &[u8]) -> Result<CharacterCardData, String> {
    if bytes.len() >= 8 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
        parse_png_character_card(bytes)
    } else {
        parse_json_character_card(bytes)
    }
}

/// Parse character card from a JSON string directly (handles BOM and markdown code fences)
pub fn parse_character_card_json_str(json_str: &str) -> Result<CharacterCardData, String> {
    let mut trimmed = json_str.trim().trim_start_matches('\u{FEFF}').trim();
    if trimmed.starts_with("```json") {
        trimmed = trimmed.trim_start_matches("```json").trim();
        if let Some(end_fence) = trimmed.rfind("```") {
            trimmed = trimmed[..end_fence].trim();
        }
    } else if trimmed.starts_with("```") {
        trimmed = trimmed.trim_start_matches("```").trim();
        if let Some(end_fence) = trimmed.rfind("```") {
            trimmed = trimmed[..end_fence].trim();
        }
    }

    if let Ok(card) = parse_json_character_card(trimmed.as_bytes()) {
        return Ok(card);
    }

    let json_slice = if let (Some(start), Some(end)) = (trimmed.find('{'), trimmed.rfind('}')) {
        if start <= end {
            &trimmed[start..=end]
        } else {
            trimmed
        }
    } else {
        trimmed
    };
    parse_json_character_card(json_slice.as_bytes())
}

fn decode_base64_flexible(raw: &str) -> Result<Vec<u8>, String> {
    let compact: String = raw.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    if compact.is_empty() {
        return Err("Empty base64 metadata chunk".to_string());
    }
    BASE64_STANDARD
        .decode(&compact)
        .or_else(|_| BASE64_NO_PAD.decode(compact.trim_end_matches('=')))
        .map_err(|e| format!("Failed to base64-decode PNG card chunk: {}", e))
}

/// Extract raw JSON bytes from a PNG's `ccv3` or `chara` metadata chunks (`tEXt`, `zTXt`, `iTXt`).
pub(crate) fn extract_png_card_json_bytes(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let decoder = png::Decoder::new(Cursor::new(bytes));
    let reader = decoder
        .read_info()
        .map_err(|e| format!("Failed to read PNG metadata info: {}", e))?;
    let info = reader.info();

    let mut candidates: Vec<(u8, String)> = Vec::new();

    for chunk in &info.utf8_text {
        if chunk.keyword.eq_ignore_ascii_case("ccv3") {
            if let Ok(text) = chunk.get_text() {
                candidates.push((0, text));
            }
        } else if chunk.keyword.eq_ignore_ascii_case("chara") {
            if let Ok(text) = chunk.get_text() {
                candidates.push((1, text));
            }
        }
    }

    for chunk in &info.compressed_latin1_text {
        if chunk.keyword.eq_ignore_ascii_case("ccv3") {
            if let Ok(text) = chunk.get_text() {
                candidates.push((0, text));
            }
        } else if chunk.keyword.eq_ignore_ascii_case("chara") {
            if let Ok(text) = chunk.get_text() {
                candidates.push((1, text));
            }
        }
    }

    for chunk in &info.uncompressed_latin1_text {
        if chunk.keyword.eq_ignore_ascii_case("ccv3") {
            candidates.push((0, chunk.text.clone()));
        } else if chunk.keyword.eq_ignore_ascii_case("chara") {
            candidates.push((1, chunk.text.clone()));
        }
    }

    candidates.sort_by_key(|(prio, _)| *prio);

    let mut last_err = None;
    for (_, payload) in candidates {
        match decode_base64_flexible(&payload) {
            Ok(decoded) => return Ok(decoded),
            Err(e) => last_err = Some(e),
        }
    }

    Err(last_err.unwrap_or_else(|| {
        "No valid 'chara' or 'ccv3' metadata chunk found in PNG character image".to_string()
    }))
}

/// Parse character card from PNG metadata chunks (`chara` or `ccv3`)
fn parse_png_character_card(bytes: &[u8]) -> Result<CharacterCardData, String> {
    let decoded_bytes = extract_png_card_json_bytes(bytes)?;
    parse_json_character_card(&decoded_bytes)
}

fn sanitize_avatar_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim().replace('\0', "");
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("javascript:")
        || lower.starts_with("vbscript:")
        || lower.starts_with("file:")
        || (lower.starts_with("data:") && !lower.starts_with("data:image/"))
    {
        return None;
    }
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("data:image/") {
        return Some(trimmed);
    }
    // Relative avatar filename: prevent path traversal and ignore placeholder strings
    let clean_rel = trimmed.trim_start_matches('/');
    if clean_rel.contains("..") || clean_rel.contains('\\') || clean_rel.eq_ignore_ascii_case("none") {
        return None;
    }
    Some(clean_rel.to_string())
}

fn sanitize_card_strings(card: &mut CharacterCardData) {
    let clean = |s: &mut String| {
        if s.contains('\0') {
            *s = s.replace('\0', "");
        }
    };
    clean(&mut card.name);
    clean(&mut card.description);
    clean(&mut card.personality);
    clean(&mut card.scenario);
    clean(&mut card.first_mes);
    clean(&mut card.mes_example);
    if let Some(ref mut s) = card.creator_notes { clean(s); }
    if let Some(ref mut s) = card.system_prompt { clean(s); }
    if let Some(ref mut s) = card.post_history_instructions { clean(s); }
    if let Some(ref mut s) = card.appearance { clean(s); }
    if let Some(ref mut s) = card.clothing { clean(s); }
    if let Some(ref mut s) = card.appearance_prose { clean(s); }
    if let Some(ref mut s) = card.wardrobe_prose { clean(s); }
    for g in &mut card.alternate_greetings { clean(g); }
    for t in &mut card.tags { clean(t); }
    if let Some(av) = card.avatar.clone() {
        card.avatar = sanitize_avatar_url(&av);
    }
    if let Some(av) = card.avatar_url.clone() {
        card.avatar_url = sanitize_avatar_url(&av);
    }
}

fn parse_character_book_value(val: &serde_json::Value) -> Option<CharacterLorebook> {
    let obj = val.as_object()?;
    let entries_val = obj.get("entries")?.as_array()?;
    let mut entries = Vec::new();

    for (idx, item) in entries_val.iter().enumerate() {
        let Some(eobj) = item.as_object() else { continue };
        let keys: Vec<String> = if let Some(arr) = eobj.get("keys").and_then(|v| v.as_array()) {
            arr.iter()
                .filter_map(|k| k.as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .collect()
        } else if let Some(s) = eobj.get("keys").and_then(|v| v.as_str()) {
            s.split(',')
                .map(|p| p.trim().to_string())
                .filter(|p| !p.is_empty())
                .collect()
        } else {
            Vec::new()
        };

        let content = eobj
            .get("content")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if content.is_empty() {
            continue;
        }
        entries.push(LorebookEntry {
            keys,
            content,
            enabled: eobj.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true),
            insertion_order: eobj
                .get("insertion_order")
                .and_then(|v| v.as_i64())
                .unwrap_or(idx as i64) as i32,
            case_sensitive: eobj.get("case_sensitive").and_then(|v| v.as_bool()),
        });
    }

    Some(CharacterLorebook {
        name: obj.get("name").and_then(|v| v.as_str()).map(|s| s.to_string()),
        token_budget: obj.get("token_budget").and_then(|v| v.as_u64()).map(|n| n as usize),
        entries,
    })
}

/// Parse character card from JSON bytes (supporting TavernCard V1, V2, and V3 JSON schemas)
fn parse_json_character_card(bytes: &[u8]) -> Result<CharacterCardData, String> {
    let clean_bytes = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        &bytes[3..]
    } else {
        bytes
    };

    if let Ok(mut wrapper) = serde_json::from_slice::<TavernCardV2Wrapper>(clean_bytes) {
        sanitize_card_strings(&mut wrapper.data);
        crate::cards::enrich_character_card(&mut wrapper.data);
        return Ok(wrapper.data);
    }

    if let Ok(mut direct) = serde_json::from_slice::<CharacterCardData>(clean_bytes) {
        sanitize_card_strings(&mut direct);
        crate::cards::enrich_character_card(&mut direct);
        return Ok(direct);
    }

    if let Ok(val) = serde_json::from_slice::<serde_json::Value>(clean_bytes) {
        let card_obj = val
            .get("data")
            .and_then(|v| v.as_object())
            .or_else(|| val.as_object());

        if let Some(obj) = card_obj {
            let pick = |keys: &[&str]| -> Option<String> {
                for k in keys {
                    if let Some(s) = obj.get(*k).and_then(|v| v.as_str()) {
                        return Some(s.to_string());
                    }
                    if let Some(s) = val.get(*k).and_then(|v| v.as_str()) {
                        return Some(s.to_string());
                    }
                }
                None
            };

            let name = pick(&["name", "char_name", "character_name"]).unwrap_or_else(|| "Unnamed".to_string());
            let description = pick(&["description", "char_persona", "bio"]).unwrap_or_default();
            let personality = pick(&["personality", "mind"]).unwrap_or_default();
            let scenario = pick(&["scenario", "world_scenario", "setting"]).unwrap_or_default();
            let first_mes = pick(&["first_mes", "first_message", "init_message", "greeting"]).unwrap_or_default();
            let mes_example = pick(&["mes_example", "example_dialogs", "example_dialogue"]).unwrap_or_default();
            let system_prompt = pick(&["system_prompt"]);
            let post_history_instructions = pick(&["post_history_instructions"]);
            let appearance = pick(&["appearance"]);
            let clothing = pick(&["clothing", "attire", "outfit"]);

            let mut alternate_greetings = Vec::new();
            if let Some(arr) = obj
                .get("alternate_greetings")
                .or_else(|| obj.get("first_messages"))
                .and_then(|v| v.as_array())
            {
                for item in arr {
                    if let Some(s) = item.as_str() {
                        if !s.is_empty() && s != first_mes && !alternate_greetings.iter().any(|g| g == s) {
                            alternate_greetings.push(s.to_string());
                        }
                    }
                }
            }

            let mut extensions = std::collections::HashMap::new();
            if let Some(ext_obj) = obj.get("extensions").and_then(|v| v.as_object()) {
                for (k, v) in ext_obj {
                    extensions.insert(k.clone(), v.clone());
                }
            }
            if let Some(av) = pick(&["avatar", "avatar_url"]) {
                if let Some(av_url) = sanitize_avatar_url(&av) {
                    extensions.insert("avatar".to_string(), serde_json::Value::String(av_url));
                }
            }

            let tags = obj
                .get("tags")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|t| {
                            t.as_str()
                                .map(|s| s.to_string())
                                .or_else(|| t.get("name").and_then(|n| n.as_str()).map(|s| s.to_string()))
                        })
                        .collect()
                })
                .unwrap_or_default();

            let string_vec = |key: &str| -> Vec<String> {
                obj.get(key)
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|x| x.as_str().map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default()
            };

            let character_book = obj
                .get("character_book")
                .and_then(parse_character_book_value);

            let av_opt = extensions
                .get("avatar")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());

            let mut card = CharacterCardData {
                name,
                description,
                personality,
                scenario,
                first_mes,
                mes_example,
                creator_notes: pick(&["creator_notes"]),
                system_prompt,
                post_history_instructions,
                alternate_greetings,
                tags,
                appearance,
                clothing,
                appearance_prose: pick(&["appearance_prose", "appearanceProse"]),
                wardrobe_prose: pick(&["wardrobe_prose", "wardrobeProse"]),
                default_attire: string_vec("default_attire"),
                signature_features: string_vec("signature_features"),
                visual_source: pick(&["visual_source"]),
                avatar: av_opt.clone(),
                avatar_url: av_opt,
                character_book,
                extensions,
            };
            sanitize_card_strings(&mut card);
            crate::cards::enrich_character_card(&mut card);
            return Ok(card);
        }
    }

    Err("Failed to deserialize character data: unknown or invalid format".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_test_png_with_text_chunk(keyword: &str, text: &str) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, 1, 1);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .add_text_chunk(keyword.to_string(), text.to_string())
            .expect("add tEXt chunk");
        let mut writer = encoder.write_header().expect("write PNG header");
        writer.write_image_data(&[255, 255, 255, 255]).expect("write pixel");
        drop(writer);
        out
    }

    #[test]
    fn test_parse_png_chara_and_ccv3_unpadded() {
        let json_v2 = r#"{"spec":"chara_card_v2","spec_version":"2.0","data":{"name":"Elena","description":"Scholar","personality":"Calm","scenario":"Library","first_mes":"Hello.","mes_example":""}}"#;
        let b64_unpadded = BASE64_NO_PAD.encode(json_v2.as_bytes());
        let png_bytes = build_test_png_with_text_chunk("chara", &b64_unpadded);
        let parsed = parse_character_card_bytes(&png_bytes).expect("Should parse chara PNG");
        assert_eq!(parsed.name, "Elena");

        let json_v3 = r#"{"spec":"chara_card_v3","spec_version":"3.0","data":{"name":"Elena V3","description":"Archmage","personality":"Wise","scenario":"Tower","first_mes":"Greetings.","mes_example":""}}"#;
        let b64_v3 = BASE64_STANDARD.encode(json_v3.as_bytes());
        let png_v3 = build_test_png_with_text_chunk("ccv3", &b64_v3);
        let parsed_v3 = parse_character_card_bytes(&png_v3).expect("Should parse ccv3 PNG");
        assert_eq!(parsed_v3.name, "Elena V3");
    }

    #[test]
    fn test_parse_bom_markdown_tags_lorebook_and_avatar_sanitization() {
        let raw = "\u{FEFF}```json\n{\"name\":\"Aria\",\"first_message\":\"Hi!\",\"avatar\":\"javascript:alert(1)\",\"tags\":[{\"name\":\"Fantasy\"}],\"character_book\":{\"name\":\"Lore\",\"entries\":[{\"keys\":\"tower, magic\",\"content\":\"The tower floats.\"}]}}\n```";
        let card = parse_character_card_json_str(raw).expect("Should parse wrapped JSON");
        assert_eq!(card.name, "Aria");
        assert_eq!(card.first_mes, "Hi!");
        assert_eq!(card.tags, vec!["Fantasy"]);
        assert!(card.avatar.is_none(), "Unsafe javascript: avatar must be rejected");
        let book = card.character_book.expect("Should preserve character_book");
        assert_eq!(book.entries.len(), 1);
        assert_eq!(book.entries[0].keys, vec!["tower", "magic"]);
    }

    #[test]
    fn test_malformed_card_returns_error_not_panic() {
        assert!(parse_character_card_bytes(b"\x89PNG\r\n\x1a\ncorrupt").is_err());
        assert!(parse_character_card_json_str("not valid json").is_err());
    }
}
