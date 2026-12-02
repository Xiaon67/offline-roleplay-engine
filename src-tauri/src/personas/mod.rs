use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UserPersona {
    pub id: String,
    pub name: String,
    pub avatar_path: Option<String>,
    pub gender_identity: String,
    pub pronouns: String,
    pub age: String,
    pub physical_appearance: String,
    pub default_clothing: Vec<String>,
    pub personality_traits: Vec<String>,
    pub backstory: String,
    pub speech_style: String,
    pub is_default: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Default for UserPersona {
    fn default() -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            name: "User".to_string(),
            avatar_path: None,
            gender_identity: "".to_string(),
            pronouns: "".to_string(),
            age: "".to_string(),
            physical_appearance: "".to_string(),
            default_clothing: Vec::new(),
            personality_traits: Vec::new(),
            backstory: "".to_string(),
            speech_style: "".to_string(),
            is_default: true,
            created_at: chrono::Utc::now().timestamp_millis(),
            updated_at: chrono::Utc::now().timestamp_millis(),
        }
    }
}

impl UserPersona {
    /// Returns the non-empty trimmed persona name, falling back to `"User"`.
    pub fn effective_name(&self) -> &str {
        let trimmed = self.name.trim();
        if trimmed.is_empty() {
            "User"
        } else {
            trimmed
        }
    }

    /// Formats the immutable persona dossier for the 100% STATIC Prefix-Locked System Prompt (`messages[0]`).
    /// Excludes dynamic attire to guarantee KV-cache re-use across turns.
    pub fn format_immutable_dossier(&self) -> String {
        let name = self.effective_name();
        let mut out = String::new();
        out.push_str(&format!("### USER PERSONA DOSSIER: {}\n", name));
        out.push_str(&format!("- Name: {}\n", name));

        if !self.gender_identity.trim().is_empty() {
            out.push_str(&format!("- Gender Identity: {}\n", self.gender_identity.trim()));
        }
        if !self.pronouns.trim().is_empty() {
            out.push_str(&format!("- Pronouns: {}\n", self.pronouns.trim()));
        }
        if !self.age.trim().is_empty() {
            out.push_str(&format!("- Age: {}\n", self.age.trim()));
        }
        if !self.physical_appearance.trim().is_empty() {
            out.push_str(&format!(
                "- Physical Features & Anatomy: {}\n",
                self.physical_appearance.trim()
            ));
        }

        let traits: Vec<&str> = self
            .personality_traits
            .iter()
            .map(|t| t.trim())
            .filter(|t| !t.is_empty())
            .collect();
        if !traits.is_empty() {
            out.push_str(&format!("- Personality Traits: {}\n", traits.join(", ")));
        }

        if !self.speech_style.trim().is_empty() {
            out.push_str(&format!("- Speech Style & Tone: {}\n", self.speech_style.trim()));
        }
        if !self.backstory.trim().is_empty() {
            out.push_str(&format!("- Background & History: {}\n", self.backstory.trim()));
        }

        out
    }

    /// Resolves active attire for the pre-turn dynamic injection (Depth 1).
    pub fn resolve_active_attire(&self, live_user_attire: &str) -> String {
        if !live_user_attire.trim().is_empty() {
            live_user_attire.trim().to_string()
        } else {
            let clothing: Vec<&str> = self
                .default_clothing
                .iter()
                .map(|c| c.trim())
                .filter(|c| !c.is_empty())
                .collect();
            if !clothing.is_empty() {
                clothing.join(", ")
            } else {
                "Casual, comfortable everyday clothes".to_string()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_immutable_dossier_excludes_clothing_and_empty_fields() {
        let persona = UserPersona {
            name: "  Kaelen  ".to_string(),
            gender_identity: "Male".to_string(),
            pronouns: "he/him".to_string(),
            age: "".to_string(),
            physical_appearance: "Tall with silver eyes".to_string(),
            default_clothing: vec!["Black trenchcoat".to_string(), "".to_string()],
            personality_traits: vec!["Stoic".to_string(), "  ".to_string(), "Loyal".to_string()],
            backstory: "Former ranger.".to_string(),
            speech_style: "Terse".to_string(),
            ..Default::default()
        };

        let dossier = persona.format_immutable_dossier();
        assert!(dossier.contains("### USER PERSONA DOSSIER: Kaelen"));
        assert!(dossier.contains("- Name: Kaelen"));
        assert!(dossier.contains("- Gender Identity: Male"));
        assert!(dossier.contains("- Pronouns: he/him"));
        assert!(!dossier.contains("- Age:"));
        assert!(dossier.contains("- Personality Traits: Stoic, Loyal"));
        assert!(!dossier.contains("Black trenchcoat"));
    }

    #[test]
    fn test_resolve_active_attire_precedence_and_empty_fallback() {
        let mut persona = UserPersona::default();
        assert_eq!(
            persona.resolve_active_attire("   "),
            "Casual, comfortable everyday clothes"
        );

        persona.default_clothing = vec!["  ".to_string(), "Leather jacket".to_string(), "Boots".to_string()];
        assert_eq!(persona.resolve_active_attire(""), "Leather jacket, Boots");
        assert_eq!(persona.resolve_active_attire("  Silk robe  "), "Silk robe");
    }

    #[test]
    fn test_effective_name_fallback() {
        let persona = UserPersona {
            name: "   ".to_string(),
            ..Default::default()
        };
        assert_eq!(persona.effective_name(), "User");
    }
}
