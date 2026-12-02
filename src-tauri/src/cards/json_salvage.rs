use serde::{Deserialize, Deserializer, Serialize};

fn deserialize_null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    T: Default + Deserialize<'de>,
    D: Deserializer<'de>,
{
    let opt = Option::deserialize(deserializer)?;
    Ok(opt.unwrap_or_default())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SalvagedVisualDossier {
    #[serde(deserialize_with = "deserialize_null_default")]
    pub appearance_prose: String,
    #[serde(deserialize_with = "deserialize_null_default")]
    pub wardrobe_prose: String,
    #[serde(deserialize_with = "deserialize_null_default")]
    pub itemized_attire: Vec<String>,
    #[serde(deserialize_with = "deserialize_null_default")]
    pub signature_features: Vec<String>,
}

/// Repairs truncated or markdown-wrapped JSON emitted by local LLMs that hit max_tokens mid-stream.
pub fn parse_or_salvage_visual_dossier(raw_llm_output: &str) -> Result<SalvagedVisualDossier, String> {
    let cleaned = extract_json_object_slice(raw_llm_output);
    if cleaned.is_empty() {
        return Err("Empty visual dossier output".to_string());
    }

    // Fast path: valid complete JSON
    if let Ok(valid) = serde_json::from_str::<SalvagedVisualDossier>(cleaned) {
        return Ok(valid);
    }

    // Slow path: Deterministic Pushdown Automaton (PDA) JSON repair
    let repaired = repair_truncated_json(cleaned);
    if let Ok(salvaged) = serde_json::from_str::<SalvagedVisualDossier>(&repaired) {
        return Ok(salvaged);
    }

    // Ultimate fallback: Regex field-level emergency extraction
    let emergency = emergency_regex_field_salvage(cleaned);
    if emergency.appearance_prose.is_empty()
        && emergency.wardrobe_prose.is_empty()
        && emergency.itemized_attire.is_empty()
        && emergency.signature_features.is_empty()
    {
        return Err("Could not extract any visual dossier fields from output".to_string());
    }
    Ok(emergency)
}

fn extract_json_object_slice(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(start) = trimmed.find('{') {
        let slice = &trimmed[start..];
        if let Some(fence) = slice.rfind("```") {
            let before_fence = slice[..fence].trim();
            if !before_fence.is_empty() {
                return before_fence;
            }
        }
        return slice;
    }
    trimmed
}

/// Single-pass Pushdown Automaton that repairs EOF-truncated JSON strings, arrays, and objects.
pub fn repair_truncated_json(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    let mut stack: Vec<char> = Vec::new();
    let mut in_string = false;
    let mut escape_next = false;

    for ch in input.chars() {
        if escape_next {
            out.push(ch);
            escape_next = false;
            continue;
        }

        if ch == '\\' && in_string {
            out.push(ch);
            escape_next = true;
            continue;
        }

        if ch == '"' {
            in_string = !in_string;
            out.push(ch);
            continue;
        }

        if !in_string {
            match ch {
                '{' => stack.push('}'),
                '[' => stack.push(']'),
                '}' | ']' => {
                    if stack.last() == Some(&ch) {
                        stack.pop();
                    }
                }
                _ => {}
            }
        }

        out.push(ch);
    }

    // 1. If truncated inside an escape sequence (e.g., trailing `\` or incomplete `\u12`), strip it
    if escape_next {
        out.pop();
    } else if in_string {
        if let Some(u_pos) = out.rfind("\\u") {
            let tail = &out[u_pos + 2..];
            if tail.len() < 4 && tail.chars().all(|c| c.is_ascii_hexdigit()) {
                out.truncate(u_pos);
            }
        }
    }

    // 2. Close unclosed string literal
    if in_string {
        out.push('"');
    }

    // 3. Clean up dangling tokens outside strings (trailing commas, colons, partial literals, or orphaned keys)
    let mut trimmed = out.trim_end().to_string();

    // Strip incomplete bare literal after `:` or `,` or `[` (e.g. `{"a": tr` or `[nul`)
    for partial in ["tru", "tr", "t", "fals", "fal", "fa", "f", "nul", "nu", "n"] {
        if trimmed.ends_with(partial) {
            let prefix_len = trimmed.len() - partial.len();
            let prev_char = trimmed[..prefix_len].chars().next_back();
            if matches!(prev_char, Some(':' | ',' | '[' | ' ')) {
                let before_ws = trimmed[..prefix_len].trim_end();
                if before_ws.ends_with(':') || before_ws.ends_with(',') || before_ws.ends_with('[') {
                    trimmed.truncate(prefix_len);
                    trimmed = trimmed.trim_end().to_string();
                    break;
                }
            }
        }
    }

    loop {
        if trimmed.ends_with(',') {
            trimmed.pop();
            trimmed = trimmed.trim_end().to_string();
        } else if trimmed.ends_with(':') {
            // A key was emitted right before EOF without a value: supply null
            trimmed.push_str(" null");
            break;
        } else {
            break;
        }
    }

    // 4. If an object ends with an orphaned key string `{"a": "b", "danglingKey"` with no colon:
    if stack.last() == Some(&'}') && has_dangling_object_key(&trimmed) {
        trimmed.push_str(": null");
    }

    // 5. Pop and append all unclosed brackets/braces in LIFO order
    while let Some(closing) = stack.pop() {
        trimmed.push(closing);
    }

    trimmed
}

fn has_dangling_object_key(s: &str) -> bool {
    // Checks if the last non-whitespace token inside an open object `{ ... "key"` is preceded by `,` or `{`
    if !s.ends_with('"') {
        return false;
    }
    let without_end = &s[..s.len() - 1];
    let chars: Vec<(usize, char)> = without_end.char_indices().collect();
    // Walk backwards carefully to locate the matching unescaped opening quote
    let mut i = chars.len();
    while i > 0 {
        i -= 1;
        let (byte_pos, ch) = chars[i];
        if ch == '"' {
            // Count consecutive backslashes preceding this quote
            let mut bs = 0usize;
            let mut k = i;
            while k > 0 && chars[k - 1].1 == '\\' {
                bs += 1;
                k -= 1;
            }
            if bs % 2 == 0 {
                let prefix = s[..byte_pos].trim_end();
                return prefix.ends_with(',') || prefix.ends_with('{');
            }
        }
    }
    false
}

fn unescape_json_fragment(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('/') => out.push('/'),
                Some(other) => out.push(other),
                None => break,
            }
        } else {
            out.push(c);
        }
    }
    out.trim().to_string()
}

fn emergency_regex_field_salvage(raw: &str) -> SalvagedVisualDossier {
    let extract_str = |key: &str| -> String {
        let pattern = format!(r#""{}"\s*:\s*"((?:[^"\\]|\\.)*)(?:"|$)"#, regex::escape(key));
        regex::Regex::new(&pattern)
            .ok()
            .and_then(|re| re.captures(raw))
            .and_then(|cap| cap.get(1).map(|m| unescape_json_fragment(m.as_str())))
            .unwrap_or_default()
    };

    let extract_vec = |key: &str| -> Vec<String> {
        let pattern = format!(r#""{}"\s*:\s*\[(.*?)(\]|$)"#, regex::escape(key));
        if let Ok(re) = regex::Regex::new(&pattern) {
            if let Some(cap) = re.captures(raw) {
                if let Some(inner) = cap.get(1) {
                    let item_re = regex::Regex::new(r#""((?:[^"\\]|\\.)+)""#).unwrap();
                    return item_re
                        .captures_iter(inner.as_str())
                        .filter_map(|c| c.get(1).map(|m| unescape_json_fragment(m.as_str())))
                        .filter(|s| !s.is_empty())
                        .collect();
                }
            }
        }
        Vec::new()
    };

    SalvagedVisualDossier {
        appearance_prose: extract_str("appearanceProse"),
        wardrobe_prose: extract_str("wardrobeProse"),
        itemized_attire: extract_vec("itemizedAttire"),
        signature_features: extract_vec("signatureFeatures"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_repair_truncated_json_string_and_array() {
        let truncated = r#"{"appearanceProse": "Flawless marble skin.", "wardrobeProse": "A skin-tight bodysuit"#;
        let repaired = repair_truncated_json(truncated);
        assert!(repaired.ends_with(r#"bodysuit"}"#));
        let val: serde_json::Value = serde_json::from_str(&repaired).expect("Should parse as valid json");
        assert_eq!(val["wardrobeProse"], "A skin-tight bodysuit");
    }

    #[test]
    fn test_parse_or_salvage_visual_dossier() {
        let truncated = r#"{"appearanceProse": "Angular jawline and striking grey eyes.", "wardrobeProse": "Tight dolphin shorts"#;
        let res = parse_or_salvage_visual_dossier(truncated).expect("Should salvage successfully");
        assert_eq!(res.appearance_prose, "Angular jawline and striking grey eyes.");
        assert_eq!(res.wardrobe_prose, "Tight dolphin shorts");
    }

    #[test]
    fn test_salvage_dangling_colon_orphaned_key_unicode_escape_and_escaped_quotes() {
        let dangling_colon = r#"```json
{"appearanceProse": "Tall elf with silver hair.", "wardrobeProse": "#;
        let res1 = parse_or_salvage_visual_dossier(dangling_colon).expect("Dangling colon should salvage");
        assert_eq!(res1.appearance_prose, "Tall elf with silver hair.");
        assert_eq!(res1.wardrobe_prose, "");

        let orphaned_key = r#"{"appearanceProse": "Amber eyes.", "wardrobeProse"#;
        let res2 = parse_or_salvage_visual_dossier(orphaned_key).expect("Orphaned key should salvage");
        assert_eq!(res2.appearance_prose, "Amber eyes.");

        let broken_unicode_and_quotes = r#"{"appearanceProse": "Warm smile.", "wardrobeProse": "A \"silk\" coat\u12"#;
        let res3 = parse_or_salvage_visual_dossier(broken_unicode_and_quotes).expect("Unicode cutoff should salvage");
        assert_eq!(res3.wardrobe_prose, "A \"silk\" coat");

        assert!(parse_or_salvage_visual_dossier("not json at all").is_err());
    }
}
