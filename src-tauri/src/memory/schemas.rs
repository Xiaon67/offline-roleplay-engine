use crate::memory::garment_engine::{DeterministicGarmentEngine, GarmentSlot};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Persona {
    pub id: String,
    pub name: String,
    pub pronouns: String,
    pub gender_identity: String,
    pub age: String,
    pub physical_appearance: String,
    pub default_attire: Vec<String>,
    pub personality_traits: Vec<String>,
    pub backstory: String,
    pub speech_style: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchivalEpisodeRecall {
    pub chunk_id: String,
    pub turn_range: (u32, u32),
    pub summary: String,
    pub relevance_score: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryBlock {
    pub snapshot_id: String,
    pub session_id: String,
    pub turn_index: u32,
    pub current_mood: String,
    pub current_scene_location: String,
    pub hidden_character_goal: String,
    pub trust_score: f32, // Clamped [-100.0, +100.0]
    pub intimacy_stage: String,
    pub known_user_secrets: Vec<String>,
    pub active_promises: Vec<String>,
    pub character_garments: Vec<GarmentSlot>,
    pub user_garments: Vec<GarmentSlot>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextFrame {
    pub session_id: String,
    pub character_name: String,
    pub active_persona: Persona,
    pub working_memory: MemoryBlock,
    pub archival_recalls: Vec<ArchivalEpisodeRecall>,
    pub triggered_lore_blocks: Vec<String>,
    pub stride_floor_turn: u32,
}

fn escape_xml_attr(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

impl ContextFrame {
    /// Compiles the Depth-1 Ephemeral State Frame (Zone 2) injected immediately before the latest User message.
    pub fn compile_depth_one_xml(&self) -> String {
        let char_wardrobe_xml = DeterministicGarmentEngine::compile_inhibition_xml(
            &self.character_name,
            self.working_memory.turn_index,
            &self.working_memory.character_garments,
        );

        let user_wardrobe_xml = DeterministicGarmentEngine::compile_inhibition_xml(
            &self.active_persona.name,
            self.working_memory.turn_index,
            &self.working_memory.user_garments,
        );

        let archival_str = if self.archival_recalls.is_empty() {
            "None recalled for this turn.".to_string()
        } else {
            self.archival_recalls
                .iter()
                .map(|r| format!("  - [Turns {}..{}]: {}", r.turn_range.0, r.turn_range.1, r.summary))
                .collect::<Vec<_>>()
                .join("\n")
        };

        let lore_str = if self.triggered_lore_blocks.is_empty() {
            String::new()
        } else {
            format!(
                "\n<activated_world_lore>\n{}\n</activated_world_lore>",
                self.triggered_lore_blocks.join("\n---\n")
            )
        };

        let clamped_trust = if self.working_memory.trust_score.is_finite() {
            self.working_memory.trust_score.clamp(-100.0, 100.0)
        } else {
            0.0
        };

        format!(
            "<context_frame turn=\"{turn}\">\n\
             <active_protagonist_dossier name=\"{u_name_attr}\" pronouns=\"{u_pro_attr}\">\n\
             - Physical Appearance & Anatomy: {u_app}\n\
             - Temperament & Backstory: {u_traits} | {u_back}\n\
             - Speech Style: {u_speech}\n\
             </active_protagonist_dossier>\n\n\
             <letta_working_memory>\n\
             - Scene Location: {loc}\n\
             - {c_name}'s Current Mood: {mood}\n\
             - {c_name}'s Unspoken Goal: {goal}\n\
             - Relationship Telemetry: Trust {trust:+.0}/100 (Stage: {stage})\n\
             - Known Secrets About {u_name}: {secrets}\n\
             - Active Promises: {promises}\n\
             </letta_working_memory>\n\n\
             <archival_episodic_memory>\n\
             {archival}\n\
             </archival_episodic_memory>\n\n\
             {char_wardrobe}\n\n\
             {user_wardrobe}{lore}\n\n\
             <agency_and_voice_mandate>\n\
             - Address and react to {u_name} ({u_pro}) using the active protagonist dossier above.\n\
             - Depict ONLY {c_name}'s internal thoughts, physical actions, and spoken dialogue.\n\
             - NEVER write dialogue, thoughts, or actions for {u_name}.\n\
             </agency_and_voice_mandate>\n\
             </context_frame>",
            turn = self.working_memory.turn_index,
            u_name_attr = escape_xml_attr(&self.active_persona.name),
            u_pro_attr = escape_xml_attr(&self.active_persona.pronouns),
            u_name = self.active_persona.name,
            u_pro = self.active_persona.pronouns,
            u_app = self.active_persona.physical_appearance,
            u_traits = self.active_persona.personality_traits.join(", "),
            u_back = self.active_persona.backstory,
            u_speech = self.active_persona.speech_style,
            loc = self.working_memory.current_scene_location,
            c_name = self.character_name,
            mood = self.working_memory.current_mood,
            goal = self.working_memory.hidden_character_goal,
            trust = clamped_trust,
            stage = self.working_memory.intimacy_stage,
            secrets = if self.working_memory.known_user_secrets.is_empty() {
                "None yet".to_string()
            } else {
                self.working_memory.known_user_secrets.join("; ")
            },
            promises = if self.working_memory.active_promises.is_empty() {
                "None active".to_string()
            } else {
                self.working_memory.active_promises.join("; ")
            },
            archival = archival_str,
            char_wardrobe = char_wardrobe_xml,
            user_wardrobe = user_wardrobe_xml,
            lore = lore_str,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compile_depth_one_xml_escapes_and_clamps() {
        let frame = ContextFrame {
            session_id: "s1".to_string(),
            character_name: "Aria".to_string(),
            active_persona: Persona {
                id: "p1".to_string(),
                name: "Alex \"Shadow\"".to_string(),
                pronouns: "they/them".to_string(),
                gender_identity: "Non-binary".to_string(),
                age: "25".to_string(),
                physical_appearance: "Tall".to_string(),
                default_attire: vec![],
                personality_traits: vec!["Calm".to_string()],
                backstory: "Traveler".to_string(),
                speech_style: "Direct".to_string(),
                is_default: true,
            },
            working_memory: MemoryBlock {
                snapshot_id: "snap1".to_string(),
                session_id: "s1".to_string(),
                turn_index: 12,
                current_mood: "Guarded".to_string(),
                current_scene_location: "Library".to_string(),
                hidden_character_goal: "Test".to_string(),
                trust_score: 250.0,
                intimacy_stage: "Bonded".to_string(),
                known_user_secrets: vec![],
                active_promises: vec![],
                character_garments: vec![],
                user_garments: vec![],
            },
            archival_recalls: vec![],
            triggered_lore_blocks: vec![],
            stride_floor_turn: 0,
        };

        let xml = frame.compile_depth_one_xml();
        assert!(xml.contains("name=\"Alex &quot;Shadow&quot;\""));
        assert!(xml.contains("Trust +100/100"));
        assert!(xml.contains("NEVER write dialogue, thoughts, or actions for Alex \"Shadow\"."));
    }
}
