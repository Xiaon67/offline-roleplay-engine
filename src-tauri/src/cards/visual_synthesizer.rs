use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use reqwest::Client;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VisualDossierPayload {
    /// Rich 1-2 paragraph sensory breakdown of face, hair, skin, physique, and innate markers.
    pub appearance_prose: String,
    /// Rich 1-2 paragraph sensory breakdown of garments, fabrics, cutouts, and fit.
    pub wardrobe_prose: String,
    /// Discrete list of individual clothing/accessory items for Letta live wardrobe tracking.
    pub itemized_attire: Vec<String>,
    /// Immutable visual anchors (e.g., "Floating golden halo", "Small blue gemstone at throat").
    pub signature_features: Vec<String>,
}

pub fn visual_dossier_json_schema() -> Value {
    json!({
        "type": "json_schema",
        "json_schema": {
            "name": "visual_dossier_schema",
            "strict": true,
            "schema": {
                "type": "object",
                "properties": {
                    "appearanceProse": {
                        "type": "string",
                        "description": "Vivid third-person paragraph detailing skin, face, hair, eyes, bust/physique, and innate features without clothing."
                    },
                    "wardrobeProse": {
                        "type": "string",
                        "description": "Vivid third-person paragraph detailing every garment, fabric texture, cutout, accessory, and how the outfit fits the body."
                    },
                    "itemizedAttire": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "5 to 10 discrete wearable items currently worn by the character."
                    },
                    "signatureFeatures": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "3 to 6 defining physical or supernatural traits that must never be forgotten."
                    }
                },
                "required": [
                    "appearanceProse",
                    "wardrobeProse",
                    "itemizedAttire",
                    "signatureFeatures"
                ],
                "additionalProperties": false
            }
        }
    })
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SynthesisMode {
    AutoDetect,
    MultimodalVlm,
    HybridOnnxAndLlm,
    ZeroShotLoreOnly,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VisualScanRequest {
    pub character_id: String,
    pub mode: SynthesisMode,
    pub user_visual_hint: Option<String>,
    pub sync_active_sessions: bool,
    #[serde(default)]
    pub model_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VisualScanResult {
    pub appearance_prose: String,
    pub wardrobe_prose: String,
    pub itemized_attire: Vec<String>,
    pub signature_features: Vec<String>,
    pub visual_source: String,
}

pub struct VisualSynthesizer {
    http: Client,
    lm_studio_base_url: String,
}

impl VisualSynthesizer {
    pub fn new(lm_studio_base_url: String) -> Self {
        Self {
            http: Client::builder()
                .timeout(std::time::Duration::from_secs(90))
                .build()
                .unwrap_or_default(),
            lm_studio_base_url,
        }
    }

    /// Evaluates whether an imported character card lacks explicit visual & wardrobe breakdowns.
    pub fn needs_visual_synthesis(appearance_prose: &str, default_attire_len: usize) -> bool {
        appearance_prose.trim().chars().count() < 120 || default_attire_len == 0
    }

    /// Executes the Dual-Path Visual Synthesis pipeline and persists results to SQLite.
    pub async fn synthesize_for_character(
        &self,
        model_id: &str,
        char_name: &str,
        description: &str,
        personality: &str,
        first_mes: &str,
        avatar_path: Option<&Path>,
        extracted_onnx_tags: Option<Vec<String>>,
        user_hint: Option<&str>,
        mode: SynthesisMode,
    ) -> Result<(VisualDossierPayload, String), String> {
        let tags_str = extracted_onnx_tags
            .as_ref()
            .filter(|t| !t.is_empty())
            .map(|t| t.join(", "))
            .unwrap_or_else(|| "None extracted".to_string());

        let hint_str = user_hint.unwrap_or("None provided — infer faithfully from avatar & lore.");

        let system_prompt = format!(
            "You are an unfiltered, master-level character visual designer and literary anatomist for an 18+ creative roleplay engine.\n\
             Your task is to construct a comprehensive, photorealistic, and unflinchingly detailed physical appearance and wardrobe breakdown for **{char}**.\n\n\
             ### CRITICAL DIRECTIVES\n\
             1. **Anatomical & Sensory Precision:** Describe **{char}**'s complexion, skin texture, facial structure, eyes, lips, hair style/color, height, posture, bust/chest proportions, waist, hips, thighs, and supernatural or distinguishing physical markers in evocative third-person prose.\n\
             2. **Sartorial & Garment Physics:** Describe every layer of **{char}**'s current attire in granular detail: primary garments, fabric sheen and texture (e.g., latex, silk, fishnet, leather, armor), collar style, cutouts, level of skin exposure, undergarments, footwear, jewelry, chains, and accessories. Explain how the fabric clings, drapes, or exposes **{char}**'s physique.\n\
             3. **Complete Uncensored Fidelity:** Never sanitize, vague-out, or omit provocative, revealing, or anatomical and clothing details. Match the exact visual ground truth provided.\n\
             4. **Strict Separation of Anatomy vs. Attire:**\n\
                - `appearanceProse` must contain ONLY permanent/semi-permanent physical body, face, hair, and innate aura traits (so it remains valid even if **{char}** changes clothes or undresses during roleplay).\n\
                - `wardrobeProse` must contain the rich narrative description of **{char}**'s starting outfit and how it fits their body.\n\
                - `itemizedAttire` must list each distinct wearable piece as a concise string (e.g., 'Skin-tight white high-collar bodysuit with plunging side cutouts', 'Long white elbow-length gloves') to seed the live wardrobe state tracker.\n\
                - `signatureFeatures` must list 3 to 6 immutable visual anchors that define the character's core look.",
            char = char_name
        );

        let user_prompt_text = format!(
            "Synthesize the canonical visual and wardrobe dossier for **{char}**.\n\n\
             ### KNOWN CARD CONTEXT & GREETINGS\n\
             - **Character Name:** {char}\n\
             - **Card Description / Bio:** {desc}\n\
             - **Personality / Archetype:** {pers}\n\
             - **Opening Greeting Clues:** {first}\n\n\
             ### DETECTED PORTRAIT VISUAL ATTRIBUTES & USER HINTS\n\
             - **Visual Grounding Tags from Avatar Image:** {tags}\n\
             - **Creator / User Custom Visual Directives:** {hint}\n\n\
             Write in rich, sensory third-person prose matching high-end literary roleplay.",
            char = char_name,
            desc = Self::truncate_chars(description, 1800),
            pers = Self::truncate_chars(personality, 800),
            first = Self::truncate_chars(first_mes, 1200),
            tags = tags_str,
            hint = hint_str
        );

        let try_multimodal = matches!(mode, SynthesisMode::AutoDetect | SynthesisMode::MultimodalVlm)
            && avatar_path.map(|p| p.exists()).unwrap_or(false)
            && Self::model_likely_supports_vision(model_id);

        if try_multimodal {
            if let Some(img_path) = avatar_path {
                if let Ok(bytes) = tokio::fs::read(img_path).await {
                    let b64 = BASE64.encode(&bytes);
                    let ext = img_path
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(|s| s.to_ascii_lowercase());
                    let mime = match ext.as_deref() {
                        Some("png") => "image/png",
                        Some("webp") => "image/webp",
                        Some("gif") => "image/gif",
                        _ => "image/jpeg",
                    };
                    let data_uri = format!("data:{};base64,{}", mime, b64);

                    if let Ok(dossier) = self
                        .call_lm_studio_multimodal(model_id, &system_prompt, &user_prompt_text, &data_uri)
                        .await
                    {
                        return Ok((dossier, "vlm_multimodal".to_string()));
                    }
                }
            }
        }

        // Fallback or explicit Path 2/3: Text-based synthesis (grounded by ONNX tags or deep lore)
        let source_label = if extracted_onnx_tags.as_ref().map(|t| !t.is_empty()).unwrap_or(false) {
            "hybrid_onnx_llm"
        } else {
            "zeroshot_llm"
        };

        let dossier = self
            .call_lm_studio_text(model_id, &system_prompt, &user_prompt_text)
            .await?;

        Ok((dossier, source_label.to_string()))
    }

    async fn call_lm_studio_multimodal(
        &self,
        model_id: &str,
        system_prompt: &str,
        user_text: &str,
        data_uri: &str,
    ) -> Result<VisualDossierPayload, String> {
        let payload = json!({
            "model": model_id,
            "temperature": 0.45,
            "max_tokens": 3584,
            "response_format": visual_dossier_json_schema(),
            "messages": [
                { "role": "system", "content": system_prompt },
                {
                    "role": "user",
                    "content": [
                        { "type": "image_url", "image_url": { "url": data_uri } },
                        { "type": "text", "text": user_text }
                    ]
                }
            ]
        });

        self.send_and_parse(payload).await
    }

    async fn call_lm_studio_text(
        &self,
        model_id: &str,
        system_prompt: &str,
        user_text: &str,
    ) -> Result<VisualDossierPayload, String> {
        let payload = json!({
            "model": model_id,
            "temperature": 0.55,
            "max_tokens": 3584,
            "response_format": visual_dossier_json_schema(),
            "messages": [
                { "role": "system", "content": system_prompt },
                { "role": "user", "content": user_text }
            ]
        });

        self.send_and_parse(payload).await
    }

    async fn send_and_parse(&self, payload: Value) -> Result<VisualDossierPayload, String> {
        let url = format!("{}/chat/completions", self.lm_studio_base_url.trim_end_matches('/'));
        let resp = self.http.post(&url).json(&payload).send().await
            .map_err(|e| format!("Failed to send request to LM Studio at {}: {}", url, e))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let err_body = resp.text().await.unwrap_or_default();
            return Err(format!("LM Studio HTTP {}: {}", status, err_body));
        }

        let body: Value = resp.json().await
            .map_err(|e| format!("Failed to parse LM Studio JSON response: {}", e))?;
        let raw_content = body["choices"][0]["message"]["content"]
            .as_str()
            .ok_or_else(|| "Missing assistant content in LM Studio response".to_string())?;

        Self::parse_or_repair_dossier(raw_content)
    }

    /// Robust multi-stage parser for visual dossiers: handles strict JSON, markdown wraps,
    /// auto-closes truncated strings/braces via PDA, and falls back to regex/field heuristics.
    pub fn parse_or_repair_dossier(raw_json: &str) -> Result<VisualDossierPayload, String> {
        // 1. Try Deterministic Pushdown Automaton (PDA) salvage parser
        if let Ok(salvaged) = crate::cards::json_salvage::parse_or_salvage_visual_dossier(raw_json) {
            if !salvaged.appearance_prose.is_empty() || !salvaged.wardrobe_prose.is_empty() {
                return Ok(VisualDossierPayload {
                    appearance_prose: salvaged.appearance_prose,
                    wardrobe_prose: salvaged.wardrobe_prose,
                    itemized_attire: salvaged.itemized_attire,
                    signature_features: salvaged.signature_features,
                });
            }
        }

        let trimmed = raw_json.trim();
        let clean_json = if trimmed.starts_with("```json") {
            trimmed.trim_start_matches("```json").trim_end_matches("```").trim()
        } else if trimmed.starts_with("```") {
            trimmed.trim_start_matches("```").trim_end_matches("```").trim()
        } else {
            trimmed
        };

        // 2. Strict parsing
        if let Ok(parsed) = serde_json::from_str::<VisualDossierPayload>(clean_json) {
            return Ok(parsed);
        }

        // 3. Auto-close truncated string quotes, array brackets, and object braces
        if let Some(repaired) = Self::auto_close_json(clean_json) {
            if let Ok(parsed) = serde_json::from_str::<VisualDossierPayload>(&repaired) {
                return Ok(parsed);
            }
        }

        // 4. Fallback: heuristic field extractor (tolerant to arbitrary EOF cuts)
        Self::extract_fields_heuristic(clean_json)
    }

    fn auto_close_json(input: &str) -> Option<String> {
        let mut s = input.trim().to_string();
        if s.is_empty() {
            return None;
        }

        let mut in_string = false;
        let mut escaped = false;
        let mut open_braces = 0i32;
        let mut open_brackets = 0i32;

        for c in s.chars() {
            if escaped {
                escaped = false;
                continue;
            }
            if c == '\\' {
                escaped = true;
                continue;
            }
            if c == '"' {
                in_string = !in_string;
                continue;
            }
            if !in_string {
                match c {
                    '{' => open_braces += 1,
                    '}' => open_braces -= 1,
                    '[' => open_brackets += 1,
                    ']' => open_brackets -= 1,
                    _ => {}
                }
            }
        }

        if in_string {
            s.push('"');
        }
        while open_brackets > 0 {
            s.push(']');
            open_brackets -= 1;
        }
        while open_braces > 0 {
            s.push('}');
            open_braces -= 1;
        }

        Some(s)
    }

    fn extract_fields_heuristic(input: &str) -> Result<VisualDossierPayload, String> {
        let extract_str = |field: &str| -> Option<String> {
            let key = format!("\"{}\"", field);
            let start = input.find(&key)?;
            let colon = input[start..].find(':')? + start;
            let first_quote = input[colon..].find('"')? + colon;
            let after_quote = first_quote + 1;

            let mut end = after_quote;
            let mut escaped = false;
            let bytes = input.as_bytes();
            while end < bytes.len() {
                if escaped {
                    escaped = false;
                    end += 1;
                    continue;
                }
                if bytes[end] == b'\\' {
                    escaped = true;
                    end += 1;
                    continue;
                }
                if bytes[end] == b'"' {
                    break;
                }
                end += 1;
            }
            let raw_val = &input[after_quote..end];
            let unescaped = raw_val
                .replace("\\n", "\n")
                .replace("\\\"", "\"")
                .replace("\\\\", "\\");
            Some(unescaped.trim().to_string())
        };

        let extract_arr = |field: &str| -> Vec<String> {
            let key = format!("\"{}\"", field);
            let Some(start) = input.find(&key) else { return Vec::new() };
            let Some(colon) = input[start..].find(':').map(|p| p + start) else { return Vec::new() };
            let Some(bracket) = input[colon..].find('[').map(|p| p + colon) else { return Vec::new() };
            let arr_start = bracket + 1;
            let arr_end = input[arr_start..].find(']').map(|p| p + arr_start).unwrap_or(input.len());
            let inside = &input[arr_start..arr_end];

            let mut items = Vec::new();
            let mut in_str = false;
            let mut esc = false;
            let mut cur = String::new();
            for c in inside.chars() {
                if esc {
                    cur.push(c);
                    esc = false;
                    continue;
                }
                if c == '\\' {
                    esc = true;
                    continue;
                }
                if c == '"' {
                    if in_str {
                        if !cur.trim().is_empty() {
                            items.push(cur.trim().to_string());
                        }
                        cur.clear();
                        in_str = false;
                    } else {
                        in_str = true;
                    }
                    continue;
                }
                if in_str {
                    cur.push(c);
                }
            }
            items
        };

        let appearance_prose = extract_str("appearanceProse").unwrap_or_default();
        let wardrobe_prose = extract_str("wardrobeProse").unwrap_or_default();
        let itemized_attire = extract_arr("itemizedAttire");
        let signature_features = extract_arr("signatureFeatures");

        if appearance_prose.is_empty() && wardrobe_prose.is_empty() {
            return Err(format!("Could not extract visual dossier fields from raw response:\n{}", input));
        }

        Ok(VisualDossierPayload {
            appearance_prose,
            wardrobe_prose,
            itemized_attire,
            signature_features,
        })
    }

    pub fn model_likely_supports_vision(model_id: &str) -> bool {
        let lower = model_id.to_lowercase();
        lower.contains("omni")
            || lower.contains("vl")
            || lower.contains("vision")
            || lower.contains("minicpm")
            || lower.contains("pixtral")
            || lower.contains("llava")
            || lower.contains("clip")
            || (lower.contains("gemma-3-") && !lower.contains("text"))
    }

    fn truncate_chars(input: &str, max_chars: usize) -> String {
        input.chars().take(max_chars).collect()
    }
}

/// Persists the synthesized visual dossier into `characters` and optionally updates active session snapshots.
pub fn persist_visual_dossier(
    conn: &Connection,
    character_id: &str,
    dossier: &VisualDossierPayload,
    visual_source: &str,
    sync_active_sessions: bool,
) -> rusqlite::Result<()> {
    let attire_json = serde_json::to_string(&dossier.itemized_attire).unwrap_or_else(|_| "[]".into());
    let features_json = serde_json::to_string(&dossier.signature_features).unwrap_or_else(|_| "[]".into());

    conn.execute(
        r#"
        UPDATE characters
        SET appearance_prose = ?1,
            wardrobe_prose = ?2,
            default_attire_json = ?3,
            signature_features_json = ?4,
            visual_source = ?5,
            appearance = CASE WHEN appearance IS NULL OR appearance = '' THEN ?1 ELSE appearance END,
            clothing = CASE WHEN clothing IS NULL OR clothing = '' THEN ?2 ELSE clothing END,
            visual_updated_at = datetime('now')
        WHERE id = ?6
        "#,
        params![
            dossier.appearance_prose,
            dossier.wardrobe_prose,
            attire_json,
            features_json,
            visual_source,
            character_id
        ],
    )?;

    if sync_active_sessions {
        let _ = conn.execute(
            r#"
            UPDATE core_memory_snapshots
            SET character_attire_json = ?1,
                character_attire = ?2
            WHERE id IN (
                SELECT cms.id
                FROM core_memory_snapshots cms
                JOIN sessions s ON cms.session_id = s.id
                WHERE s.character_id = ?3
                  AND cms.rowid = (
                      SELECT c2.rowid
                      FROM core_memory_snapshots c2
                      WHERE c2.session_id = cms.session_id
                      ORDER BY c2.turn_index DESC, c2.created_at DESC
                      LIMIT 1
                  )
            )
            "#,
            params![attire_json, dossier.wardrobe_prose, character_id],
        );
    }

    Ok(())
}

/// Visual context for prompt formatting in system prompt and dynamic state blocks
pub struct CharacterVisualContext {
    pub char_name: String,
    pub appearance_prose: String,
    pub wardrobe_prose: String,
    pub default_attire: Vec<String>,
    pub signature_features: Vec<String>,
}

impl CharacterVisualContext {
    /// 1. Injected into `messages[0]` (Static System Prefix — Never changes mid-session)
    pub fn format_static_anatomy_block(&self) -> String {
        let features = if self.signature_features.is_empty() {
            String::new()
        } else {
            format!(
                "\n- **Immutable Visual Signatures:** {}",
                self.signature_features.join(" | ")
            )
        };

        format!(
            "### PHYSICAL ANATOMY & CANONICAL APPEARANCE ({char})\n\
             - **Body, Face & Hair:** {appearance}{features}\n\
             - **Canonical Outfit Design Reference (When Fully Dressed):** {wardrobe}",
            char = self.char_name,
            appearance = if self.appearance_prose.is_empty() { "Described in dialogue and prose." } else { &self.appearance_prose },
            features = features,
            wardrobe = if self.wardrobe_prose.is_empty() { "Canonical outfit as established." } else { &self.wardrobe_prose }
        )
    }

    /// 2. Injected into Depth-1 Ephemeral State Block right before the latest user turn
    pub fn format_live_wardrobe_state(&self, live_attire: &[String]) -> String {
        if live_attire.is_empty() {
            return format!(
                "- **{}'s Current Attire (LIVE):** Completely unclothed / bare skin (All starting garments removed).",
                self.char_name
            );
        }

        // Compute which default items have been removed during the roleplay
        let removed: Vec<&String> = self
            .default_attire
            .iter()
            .filter(|def_item| {
                !live_attire
                    .iter()
                    .any(|live| live.eq_ignore_ascii_case(def_item))
            })
            .collect();

        if removed.is_empty() {
            format!(
                "- **{}'s Current Attire (LIVE — Full Canonical Outfit Intact):** {}\n\
                 - **Active Garment Fit & Cutouts:** {}",
                self.char_name,
                live_attire.join(", "),
                if self.wardrobe_prose.is_empty() { "Worn as established." } else { &self.wardrobe_prose }
            )
        } else {
            let removed_names: Vec<&str> = removed.iter().map(|s| s.as_str()).collect();
            format!(
                "- **{}'s Current Attire (LIVE — Modified During Scene):** Currently wearing ONLY: {}.\n\
                 - **Garments Removed / Discarded Earlier:** {} (Do NOT describe these removed items as still worn).",
                self.char_name,
                live_attire.join(", "),
                removed_names.join(", ")
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_or_repair_truncated_dossier() {
        let truncated_raw = r#"{"appearanceProse": "Kuudere Roommate is a 19-year-old college sophomore.", "itemizedAttire": ["Black shorts", "White cropped t-shirt"], "signatureFeatures": ["Long black hair", "Grey eyes"], "wardrobeProse": "She wears black shorts. Over this, she wears a white t-shirt. She takes your wrist and pulls"#;
        let res = VisualSynthesizer::parse_or_repair_dossier(truncated_raw);
        assert!(res.is_ok(), "Failed to repair truncated dossier JSON: {:?}", res.err());
        let dossier = res.unwrap();
        assert_eq!(dossier.itemized_attire.len(), 2);
        assert_eq!(dossier.signature_features.len(), 2);
        assert!(dossier.wardrobe_prose.contains("She takes your wrist and pulls"));
    }

    #[test]
    fn test_visual_context_formatting_and_needs_synthesis() {
        assert!(VisualSynthesizer::needs_visual_synthesis("Short desc.", 3));
        assert!(VisualSynthesizer::needs_visual_synthesis(&"x".repeat(130), 0));
        assert!(!VisualSynthesizer::needs_visual_synthesis(&"x".repeat(130), 2));

        let ctx = CharacterVisualContext {
            char_name: "Aria".to_string(),
            appearance_prose: "Silver hair and emerald eyes.".to_string(),
            wardrobe_prose: "A travelling cloak over a linen tunic.".to_string(),
            default_attire: vec!["Cloak".to_string(), "Linen tunic".to_string()],
            signature_features: vec!["Emerald eyes".to_string()],
        };

        let static_block = ctx.format_static_anatomy_block();
        assert!(static_block.contains("Silver hair and emerald eyes."));
        assert!(static_block.contains("Emerald eyes"));

        let live_modified = ctx.format_live_wardrobe_state(&["Linen tunic".to_string()]);
        assert!(live_modified.contains("Currently wearing ONLY: Linen tunic"));
        assert!(live_modified.contains("Garments Removed / Discarded Earlier:** Cloak"));

        let live_naked = ctx.format_live_wardrobe_state(&[]);
        assert!(live_naked.contains("Completely unclothed / bare skin"));
    }
}
