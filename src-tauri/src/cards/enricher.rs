use crate::cards::types::CharacterCardData;
use regex::Regex;
use std::sync::OnceLock;

/// Clean W++ or comma-separated token lists like ("tall", "blonde hair", "blue eyes")
fn clean_token_list(raw: &str) -> String {
    let unquoted = raw
        .replace('\0', "")
        .replace('"', "")
        .replace('\'', "")
        .replace('(', "")
        .replace(')', "");
    
    unquoted
        .split('+')
        .flat_map(|part| part.split(','))
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && *s != "None" && *s != "none")
        .collect::<Vec<_>>()
        .join(", ")
}

/// Strip Discord, Patreon, Twitter, creator noise and unsafe control chars from lines
fn clean_text_block(raw: &str) -> String {
    let mut kept = Vec::new();
    for line in raw.lines() {
        let sanitized: String = line
            .chars()
            .filter(|c| !c.is_control() || *c == '\t')
            .collect();
        let t = sanitized.trim();
        let lower = t.to_lowercase();
        if lower.starts_with("nsfw on discord")
            || lower.starts_with("discord:")
            || lower.contains("discord.gg/")
            || lower.starts_with("created by")
            || lower.starts_with("character by @")
            || lower.starts_with("credit to")
            || lower.starts_with("warning:")
            || (t.starts_with("![") && t.contains("]("))
        {
            continue;
        }
        if !t.is_empty() {
            kept.push(t.to_string());
        }
    }
    kept.join(" ").trim().to_string()
}

fn take_utf8_prefix_bytes(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

/// Extract physical appearance and features from character card texts
pub fn extract_appearance(card: &CharacterCardData) -> Option<String> {
    // 1. If explicit appearance is already present, normalize and return
    if let Some(ref app) = card.appearance {
        let clean = app.trim();
        if !clean.is_empty() {
            return Some(clean.to_string());
        }
    }

    let combined = format!(
        "{}\n{}\n{}\n{}",
        card.description, card.personality, card.scenario, card.first_mes
    );

    // 2. Format A: Key-Value e.g. appearance=(...) or looks=(...) or physique=(...)
    if let Ok(re_kv) = Regex::new(r#"(?i)(?:appearance|looks|physique)\s*=\s*\(([^)]+)\)"#) {
        if let Some(caps) = re_kv.captures(&combined) {
            if let Some(m) = caps.get(1) {
                let cleaned = clean_text_block(m.as_str());
                if cleaned.len() > 3 {
                    return Some(cleaned);
                }
            }
        }
    }

    // 3. Format B: Key-Value collection of traits e.g. hair=(...), eyes=(...), height=(...), tits=(...)
    let mut collected_traits = Vec::new();
    if let Ok(re_trait_kvs) = Regex::new(r#"(?i)\b(height|hair|eyes|skin|tits|ass|physique|body|build)\s*=\s*\(([^)]+)\)"#) {
        for caps in re_trait_kvs.captures_iter(&combined) {
            if let (Some(k), Some(v)) = (caps.get(1), caps.get(2)) {
                let val = v.as_str().trim();
                if !val.is_empty() && val.len() < 80 {
                    collected_traits.push(format!("{}: {}", k.as_str().to_lowercase(), val));
                }
            }
        }
    }
    if !collected_traits.is_empty() {
        return Some(collected_traits.join(", "));
    }

    // 4. Format C: W++ format e.g. [Appearance("tall", "voluptuous", "golden hair")]
    if let Ok(re_wpp) = Regex::new(r#"(?i)\[(?:appearance|physique|looks)\s*\(([^)]+)\)\]"#) {
        if let Some(caps) = re_wpp.captures(&combined) {
            if let Some(m) = caps.get(1) {
                let cleaned = clean_token_list(m.as_str());
                if cleaned.len() > 3 {
                    return Some(cleaned);
                }
            }
        }
    }

    // 3. Format B: Bracket tags e.g. [Appearance: tall with long blonde hair, icy blue eyes]
    if let Ok(re_bracket) = Regex::new(
        r#"(?i)\[(?:appearance|physical traits|looks|physique|body|features)\s*[:=]\s*([^\]]+)\]"#,
    ) {
        if let Some(caps) = re_bracket.captures(&combined) {
            if let Some(m) = caps.get(1) {
                let cleaned = clean_text_block(m.as_str());
                if cleaned.len() > 3 {
                    return Some(cleaned);
                }
            }
        }
    }

    // 4. Format C: Markdown / Section Headers e.g. **Appearance:** ... or ### Appearance
    if let Ok(re_md) = Regex::new(
        r#"(?im)^\s*(?:\*{0,2}|#{1,4}\s*)(?:appearance|physical appearance|physical traits|looks)(?:\*{0,2})\s*[:\-]?\s*([^\n\r]+(?:(?:\n|\r\n)[ \t]*[-*•]?[^\n\r#\[]+)*)"#,
    ) {
        if let Some(caps) = re_md.captures(&combined) {
            if let Some(m) = caps.get(1) {
                let cleaned = clean_text_block(m.as_str());
                if cleaned.len() > 5 {
                    return Some(cleaned);
                }
            }
        }
    }

    // 5. Format D: Bullet points / Key-Values (Hair: ..., Eyes: ..., Height: ..., Body: ...)
    let mut trait_parts = Vec::new();
    if let Ok(re_traits) = Regex::new(
        r#"(?im)^\s*(?:[-*•]\s*)?(Hair|Eyes|Height|Body|Build|Skin|Complexion|Race|Age|Species|Wings|Horns|Tail|Ears)\s*[:=]\s*([^\n\r\[]+)"#,
    ) {
        for caps in re_traits.captures_iter(&combined) {
            if let (Some(k), Some(v)) = (caps.get(1), caps.get(2)) {
                let val = v.as_str().trim().trim_end_matches([',', ';']);
                if !val.is_empty() && val.len() > 1 && !val.eq_ignore_ascii_case("unknown") {
                    trait_parts.push(format!("{}: {}", k.as_str().trim(), val));
                }
            }
        }
    }
    if !trait_parts.is_empty() {
        return Some(trait_parts.join(", "));
    }

    // 6. Format E: Prose narrative scanning from description or first_mes
    for src in [&card.description, &card.first_mes] {
        if src.trim().is_empty() {
            continue;
        }
        for sentence in src.split(['.', '!', '?']) {
            let s = sentence.trim();
            let lower = s.to_lowercase();
            let has_body_part = lower.contains(" hair")
                || lower.contains(" eyes")
                || lower.contains(" skin")
                || lower.contains(" physique")
                || lower.contains(" body")
                || lower.contains(" wings")
                || lower.contains(" horns")
                || lower.contains(" ears")
                || lower.contains(" tail");

            let has_desc_trait = lower.contains("tall")
                || lower.contains("slender")
                || lower.contains("curvy")
                || lower.contains("voluptuous")
                || lower.contains("blonde")
                || lower.contains("blue")
                || lower.contains("green")
                || lower.contains("red")
                || lower.contains("black")
                || lower.contains("brown")
                || lower.contains("silver")
                || lower.contains("golden")
                || lower.contains("pale")
                || lower.contains("muscular")
                || lower.contains("petite")
                || lower.contains("athletic")
                || lower.contains("stands")
                || lower.contains("long")
                || lower.contains("short");

            if has_body_part && has_desc_trait {
                let clean = clean_text_block(s);
                if clean.len() >= 12 && clean.len() <= 250 {
                    return Some(clean);
                }
            }
        }
    }

    None
}

/// Extract clothing, garments, and attire from character card texts
pub fn extract_clothing(card: &CharacterCardData) -> Option<String> {
    // 1. If explicit clothing is already present, normalize and return
    if let Some(ref clo) = card.clothing {
        let clean = clo.trim();
        if !clean.is_empty() {
            return Some(clean.to_string());
        }
    }

    let combined = format!(
        "{}\n{}\n{}\n{}",
        card.description, card.personality, card.scenario, card.first_mes
    );

    // 2. Format A: Key-Value e.g. clothing=(...) or clothes=(...) or attire=(...)
    if let Ok(re_kv) = Regex::new(r#"(?i)(?:clothing|clothes|attire|outfit|wardrobe)\s*=\s*\(([^)]+)\)"#) {
        if let Some(caps) = re_kv.captures(&combined) {
            if let Some(m) = caps.get(1) {
                let cleaned = clean_text_block(m.as_str());
                if cleaned.len() > 3 {
                    return Some(cleaned);
                }
            }
        }
    }

    // 3. Format B: W++ format e.g. [Clothes("white leotard", "opera gloves", "stockings")]
    if let Ok(re_wpp) = Regex::new(r#"(?i)\[(?:clothes|clothing|outfit|attire|apparel)\s*\(([^)]+)\)\]"#) {
        if let Some(caps) = re_wpp.captures(&combined) {
            if let Some(m) = caps.get(1) {
                let cleaned = clean_token_list(m.as_str());
                if cleaned.len() > 3 {
                    return Some(cleaned);
                }
            }
        }
    }

    // 4. Format C: Bracket tags e.g. [Clothing: white celestial halterneck dress, lace gloves]
    if let Ok(re_bracket) = Regex::new(
        r#"(?i)\[(?:clothing|clothes|attire|outfit|wears|wardrobe|apparel|current clothing)\s*[:=]\s*([^\]]+)\]"#,
    ) {
        if let Some(caps) = re_bracket.captures(&combined) {
            if let Some(m) = caps.get(1) {
                let cleaned = clean_text_block(m.as_str());
                if cleaned.len() > 3 {
                    return Some(cleaned);
                }
            }
        }
    }

    // 5. Format D: Markdown / Section Headers e.g. **Clothing:** ... or ### Attire
    if let Ok(re_md) = Regex::new(
        r#"(?im)^\s*(?:\*{0,2}|#{1,4}\s*)(?:clothing|clothes|attire|outfit|wearing|wears)(?:\*{0,2})\s*[:\-]?\s*([^\n\r]+(?:(?:\n|\r\n)[ \t]*[-*•]?[^\n\r#\[]+)*)"#,
    ) {
        if let Some(caps) = re_md.captures(&combined) {
            if let Some(m) = caps.get(1) {
                let cleaned = clean_text_block(m.as_str());
                if cleaned.len() > 3 {
                    return Some(cleaned);
                }
            }
        }
    }

    // 6. Format E: Prose narrative scanning for attire in first_mes or description
    static RE_ACTION: OnceLock<Regex> = OnceLock::new();
    static RE_CONT: OnceLock<Regex> = OnceLock::new();
    let re_action = RE_ACTION.get_or_init(|| {
        Regex::new(
            r#"(?i)(?:wearing|dressed in|clad in|slips into|attired in|donning|adorned with|wears|outfit consists of|she's in|she is in|he's in|he is in|in a|in an)\s+([^.!?\n\r]+(?:dress|skirt|suit|pants|jeans|hoodie|sweatshirt|sweater|robe|shirt|tee|t-shirt|top|crop top|tank top|uniform|armor|leotard|cloak|lingerie|underwear|panties|bra|boots|shoes|sneakers|heels|gloves|stockings|tights|socks|tunic|vest|coat|corset|jacket|bikini|swimsuit|pajamas|kimono|shorts|dolphin shorts|clothes|attire|outfit)[^.!?\n\r]*)"#,
        ).unwrap()
    });
    let re_cont = RE_CONT.get_or_init(|| {
        Regex::new(
            r#"^\s*[,.]?\s*([^.!?\n\r]+(?:shorts|skirt|pants|jeans|boots|shoes|heels|stockings|tights)[^.!?\n\r]*)"#,
        ).unwrap()
    });

    for src in [&card.first_mes, &card.description] {
        if let Some(caps) = re_action.captures(src) {
            if let Some(m) = caps.get(1) {
                let mut cleaned = clean_text_block(m.as_str());
                let end_pos = m.end();
                let src_slice = &src[end_pos..];
                let lookahead = take_utf8_prefix_bytes(src_slice, 160);
                if let Some(cont_caps) = re_cont.captures(lookahead) {
                    if let Some(cont_m) = cont_caps.get(1) {
                        let cont_clean = clean_text_block(cont_m.as_str());
                        if !cont_clean.is_empty() {
                            cleaned = format!("{}, and {}", cleaned, cont_clean);
                        }
                    }
                }
                if cleaned.len() >= 6 && cleaned.len() <= 260 {
                    return Some(cleaned);
                }
            }
        }
    }

    None
}

/// Automatically enrich a CharacterCardData with extracted appearance and clothing
pub fn enrich_character_card(card: &mut CharacterCardData) {
    if card.appearance.as_ref().map(|s| s.trim().is_empty()).unwrap_or(true) {
        card.appearance = extract_appearance(card);
    }

    if card.clothing.as_ref().map(|s| s.trim().is_empty()).unwrap_or(true) {
        card.clothing = extract_clothing(card);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_wpp_format() {
        let card = CharacterCardData {
            name: "Angelica".to_string(),
            description: r#"[Appearance("tall", "voluptuous body", "golden-blonde hair", "icy blue eyes")]
[Clothes("white celestial halterneck leotard dress", "sheer mesh panel", "lace opera gloves", "golden hip belts")]"#.to_string(),
            ..Default::default()
        };

        let app = extract_appearance(&card);
        let clo = extract_clothing(&card);

        assert!(app.is_some());
        assert!(app.unwrap().contains("golden-blonde hair"));
        assert!(clo.is_some());
        assert!(clo.unwrap().contains("white celestial halterneck leotard dress"));
    }

    #[test]
    fn test_extract_bracket_format() {
        let card = CharacterCardData {
            name: "Seraphina".to_string(),
            personality: "[Appearance: Slender gothic priestess with obsidian hair and crimson eyes] [Clothing: High-collared velvet robe with silver embroidery]".to_string(),
            ..Default::default()
        };

        let app = extract_appearance(&card);
        let clo = extract_clothing(&card);

        assert_eq!(app, Some("Slender gothic priestess with obsidian hair and crimson eyes".to_string()));
        assert_eq!(clo, Some("High-collared velvet robe with silver embroidery".to_string()));
    }

    #[test]
    fn test_extract_prose_narrative() {
        let card = CharacterCardData {
            name: "Lyra".to_string(),
            first_mes: "Lyra looks up with bright green eyes and long red hair. She is wearing a soft knitted sweater and denim jeans as she sips her tea.".to_string(),
            ..Default::default()
        };

        let app = extract_appearance(&card);
        let clo = extract_clothing(&card);

        assert!(app.is_some());
        assert!(clo.is_some());
        assert!(clo.unwrap().contains("soft knitted sweater"));
    }

    #[test]
    fn test_utf8_boundary_safety_in_clothing_lookahead() {
        // Place multi-byte em-dashes right across byte 160 after the clothing match
        let padding = "—".repeat(60); // 180 bytes of 3-byte UTF-8 chars
        let card = CharacterCardData {
            name: "Yuki".to_string(),
            first_mes: format!("Yuki is wearing a crimson silk kimono {} with dark boots.", padding),
            ..Default::default()
        };
        let clo = extract_clothing(&card);
        assert!(clo.is_some());
        assert!(clo.unwrap().contains("crimson silk kimono"));
    }

    #[test]
    fn test_markdown_and_noise_stripping() {
        let card = CharacterCardData {
            name: "Nyx".to_string(),
            description: "NSFW on Discord: discord.gg/fake\n**Appearance:** Tall with obsidian horns and amber eyes\n**Clothing:** Dark leather coat".to_string(),
            ..Default::default()
        };
        let app = extract_appearance(&card).unwrap();
        let clo = extract_clothing(&card).unwrap();
        assert!(!app.contains("discord.gg"));
        assert!(app.contains("obsidian horns"));
        assert!(clo.contains("Dark leather coat"));
    }
}
