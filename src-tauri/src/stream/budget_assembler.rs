use crate::memory::wardrobe_fsm::{GarmentSlot, GarmentStatus};
use crate::stream::fsm::sanitize_roleplay_output;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Default)]
pub struct TokenizerRegistry;

impl TokenizerRegistry {
    pub fn new() -> Self {
        Self
    }

    /// Estimates token count accurately across ASCII prose, XML/JSON markup, and non-ASCII/CJK/emoji text.
    pub fn count_tokens(&self, _model_id: &str, text: &str) -> usize {
        if text.is_empty() {
            return 0;
        }
        let mut ascii_prose = 0usize;
        let mut ascii_punct = 0usize;
        let mut non_ascii = 0usize;

        for ch in text.chars() {
            if ch.is_ascii() {
                if ch.is_ascii_alphanumeric() || ch == ' ' {
                    ascii_prose += 1;
                } else {
                    ascii_punct += 1;
                }
            } else {
                non_ascii += 1;
            }
        }

        // Prose averages ~3.8 chars/token; punctuation/XML/newlines pack denser (~2.2 chars/token);
        // CJK/emoji average ~1.4 tokens per scalar value across BPE tokenizers.
        let est = (ascii_prose as f64 / 3.8)
            + (ascii_punct as f64 / 2.2)
            + (non_ascii as f64 * 1.4);
        est.ceil() as usize
    }

    /// Estimates tokens for a single chat message including role/template framing overhead.
    pub fn count_message_tokens(&self, model_id: &str, _role: &str, content: &str) -> usize {
        self.count_tokens(model_id, content) + 5
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BudgetConfig {
    pub context_limit: usize,         // e.g., 4096 or 6144
    pub reserved_output: usize,       // e.g., 600 (for 4K) or 768 (for 6K)
    pub max_lore_tokens: usize,       // e.g., 400 (for 4K) or 600 (for 6K)
    pub eviction_stride_turns: usize, // e.g., 4 turns (8 messages) evicted at once for KV stability
}

impl BudgetConfig {
    pub fn for_context_window(n_ctx: usize) -> Self {
        if n_ctx <= 4096 {
            Self {
                context_limit: n_ctx.max(1024),
                reserved_output: 600.min(n_ctx / 2),
                max_lore_tokens: 400.min(n_ctx / 8),
                eviction_stride_turns: 4,
            }
        } else {
            Self {
                context_limit: n_ctx,
                reserved_output: 768,
                max_lore_tokens: (n_ctx as f32 * 0.10) as usize,
                eviction_stride_turns: 4,
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct HistoricalMessage {
    pub turn_index: usize,
    pub role: String, // "user" | "assistant"
    pub thought_content: Option<String>,
    pub dialogue_content: String,
}

fn to_engine_garment_slot(s: &GarmentSlot) -> crate::memory::garment_engine::GarmentSlot {
    crate::memory::garment_engine::GarmentSlot {
        id: s.slot_id.clone(),
        name: s.canonical_name.clone(),
        head_nouns: s.noun_anchors.clone(),
        zone: match s.body_zone {
            crate::memory::wardrobe_fsm::BodyZone::HeadAndHalo => {
                crate::memory::garment_engine::BodyZone::HeadCrown
            }
            crate::memory::wardrobe_fsm::BodyZone::NeckAndThroat => {
                crate::memory::garment_engine::BodyZone::NeckThroat
            }
            crate::memory::wardrobe_fsm::BodyZone::UpperTorsoAndBust => {
                crate::memory::garment_engine::BodyZone::UpperTorsoBust
            }
            crate::memory::wardrobe_fsm::BodyZone::MidriffAndWaist => {
                crate::memory::garment_engine::BodyZone::MidriffWaist
            }
            crate::memory::wardrobe_fsm::BodyZone::HipsAndPelvis => {
                crate::memory::garment_engine::BodyZone::HipsPelvis
            }
            crate::memory::wardrobe_fsm::BodyZone::ArmsAndHands => {
                crate::memory::garment_engine::BodyZone::ArmsHands
            }
            crate::memory::wardrobe_fsm::BodyZone::LegsAndFeet => {
                crate::memory::garment_engine::BodyZone::LegsThighs
            }
            crate::memory::wardrobe_fsm::BodyZone::GeneralAccessory => {
                crate::memory::garment_engine::BodyZone::GeneralAccessory
            }
        },
        sensory_clause: s.sensory_clause.clone(),
        state: match &s.status {
            GarmentStatus::Worn => crate::memory::garment_engine::GarmentState::Worn,
            GarmentStatus::Displaced(d) => {
                crate::memory::garment_engine::GarmentState::Displaced(d.clone())
            }
            GarmentStatus::Damaged(d) => {
                crate::memory::garment_engine::GarmentState::Damaged(d.clone())
            }
            GarmentStatus::Removed => crate::memory::garment_engine::GarmentState::Removed,
        },
        updated_at_turn: s.last_mutated_turn,
    }
}

pub struct PromptBudgetAssembler;

impl PromptBudgetAssembler {
    /// Compiles the Stateful Wardrobe Matrix with active sensory clauses and explicit negative tombstones.
    pub fn format_wardrobe_matrix(
        char_name: &str,
        char_slots: &[GarmentSlot],
        user_name: &str,
        user_slots: &[GarmentSlot],
    ) -> String {
        let mut out = String::from("<wardrobe_state_matrix>\n");
        out.push_str(&format!(
            "## {}'s Current Physical & Garment State (STRICT ADHERENCE REQUIRED)\n",
            char_name
        ));
        Self::append_actor_slots(&mut out, char_slots);

        out.push_str(&format!("\n## {}'s Current Garment State\n", user_name));
        Self::append_actor_slots(&mut out, user_slots);
        out.push_str("</wardrobe_state_matrix>");
        out
    }

    /// Compiles the Formal Negative Inhibition & Somatic Counter-State XML Block (Depth-1).
    pub fn format_somatic_inhibition_xml(
        char_name: &str,
        turn_index: u32,
        char_slots: &[GarmentSlot],
        user_name: &str,
        user_slots: &[GarmentSlot],
    ) -> String {
        let engine_char_slots: Vec<crate::memory::garment_engine::GarmentSlot> =
            char_slots.iter().map(to_engine_garment_slot).collect();

        let mut out = crate::memory::garment_engine::DeterministicGarmentEngine::compile_inhibition_xml(
            char_name,
            turn_index,
            &engine_char_slots,
        );

        if !user_slots.is_empty() {
            out.push_str("\n\n");
            let engine_user_slots: Vec<crate::memory::garment_engine::GarmentSlot> =
                user_slots.iter().map(to_engine_garment_slot).collect();

            out.push_str(
                &crate::memory::garment_engine::DeterministicGarmentEngine::compile_inhibition_xml(
                    user_name,
                    turn_index,
                    &engine_user_slots,
                ),
            );
        }

        out
    }

    fn append_actor_slots(out: &mut String, slots: &[GarmentSlot]) {
        let mut worn = Vec::new();
        let mut displaced = Vec::new();
        let mut damaged = Vec::new();
        let mut removed = Vec::new();

        for s in slots {
            match &s.status {
                GarmentStatus::Worn => worn.push(s),
                GarmentStatus::Displaced(detail) => displaced.push((s, detail)),
                GarmentStatus::Damaged(detail) => damaged.push((s, detail)),
                GarmentStatus::Removed => removed.push(s),
            }
        }

        if worn.is_empty() && displaced.is_empty() && damaged.is_empty() {
            out.push_str("- [COMPLETELY UNCLOTHED / BARE SKIN]: All garments have been removed.\n");
        } else {
            if !worn.is_empty() {
                out.push_str("- [WORN & INTACT]:\n");
                for s in worn {
                    if let Some(clause) = &s.sensory_clause {
                        out.push_str(&format!("  • {}: {}\n", s.canonical_name, clause));
                    } else {
                        out.push_str(&format!("  • {}\n", s.canonical_name));
                    }
                }
            }
            if !displaced.is_empty() {
                out.push_str("- [DISPLACED / UNFASTENED]:\n");
                for (s, detail) in displaced {
                    out.push_str(&format!(
                        "  • {}: Currently {} (partially exposing {}).\n",
                        s.canonical_name,
                        detail,
                        s.body_zone.exposed_anatomy_label()
                    ));
                }
            }
            if !damaged.is_empty() {
                out.push_str("- [DAMAGED / TORN]:\n");
                for (s, detail) in damaged {
                    out.push_str(&format!(
                        "  • {}: {} (exposing {}).\n",
                        s.canonical_name,
                        detail,
                        s.body_zone.exposed_anatomy_label()
                    ));
                }
            }
        }

        // Explicit Negative Tombstones prevent the LLM from hallucinating removed items back on
        if !removed.is_empty() {
            out.push_str("- [REMOVED / NO LONGER WORN — DO NOT DESCRIBE AS WORN]:\n");
            for s in removed {
                out.push_str(&format!(
                    "  • {} -> REMOVED earlier in scene ({} exposed).\n",
                    s.canonical_name,
                    s.body_zone.exposed_anatomy_label()
                ));
            }
        }
    }

    /// Assembles the final OpenAI messages array within the budget using:
    /// 1. N-1 `<thought>` pruning (stripping any residual thought/telemetry from older turns)
    /// 2. Stride-aligned history windowing (for KV-cache reuse)
    /// 3. Depth-1 Ephemeral State injection
    pub fn assemble_messages(
        model_id: &str,
        tokenizer: &TokenizerRegistry,
        config: &BudgetConfig,
        static_system_prompt: &str,
        depth_1_state_block: &str,
        history: &[HistoricalMessage], // Includes latest user turn at history.last()
        persisted_floor_idx: &mut usize, // Stored per session in memory to lock KV stride
    ) -> (Vec<Value>, usize) {
        let sys_tokens = tokenizer.count_message_tokens(model_id, "system", static_system_prompt);
        let state_tokens = if depth_1_state_block.trim().is_empty() {
            0
        } else {
            tokenizer.count_message_tokens(model_id, "system", depth_1_state_block)
        };
        let max_input_tokens = config.context_limit.saturating_sub(config.reserved_output);
        let available_for_history = max_input_tokens.saturating_sub(sys_tokens + state_tokens + 24);

        if history.is_empty() {
            let mut msgs = vec![json!({ "role": "system", "content": static_system_prompt })];
            if !depth_1_state_block.trim().is_empty() {
                msgs.push(json!({ "role": "system", "content": depth_1_state_block }));
            }
            return (msgs, sys_tokens + state_tokens);
        }

        // Identify the index of the most recent assistant message (N-1) so only it keeps `<thought>`
        let last_assistant_idx = history.iter().rposition(|m| m.role == "assistant");

        // Format each message according to the N-1 Thought Retention Rule
        let formatted_history: Vec<(usize, String, String, usize)> = history
            .iter()
            .enumerate()
            .map(|(idx, msg)| {
                let clean_dialogue = if msg.role == "assistant" {
                    sanitize_roleplay_output(&msg.dialogue_content)
                } else {
                    msg.dialogue_content.clone()
                };

                let text = if Some(idx) == last_assistant_idx {
                    if let Some(thought) = &msg.thought_content {
                        let clean_thought = thought
                            .trim()
                            .trim_start_matches("<thought>")
                            .trim_start_matches("<think>")
                            .trim_end_matches("</thought>")
                            .trim_end_matches("</think>")
                            .trim();
                        if !clean_thought.is_empty() {
                            format!("<thought>\n{}\n</thought>\n\n{}", clean_thought, clean_dialogue)
                        } else {
                            clean_dialogue
                        }
                    } else {
                        clean_dialogue
                    }
                } else {
                    // Strip historical <thought> blocks from all older turns (0 .. N-2)
                    clean_dialogue
                };
                let cost = tokenizer.count_message_tokens(model_id, &msg.role, &text);
                (idx, msg.role.clone(), text, cost)
            })
            .collect();

        // Check if current floor_idx fits in budget; if it overflows, advance floor by stride
        let mut start_idx = (*persisted_floor_idx).min(formatted_history.len().saturating_sub(1));
        let stride_msgs = config.eviction_stride_turns.max(1) * 2;
        loop {
            let current_hist_tokens: usize = formatted_history[start_idx..]
                .iter()
                .map(|(_, _, _, cost)| *cost)
                .sum();

            if current_hist_tokens <= available_for_history || start_idx + 1 >= formatted_history.len() {
                break;
            }
            start_idx = (start_idx + stride_msgs).min(formatted_history.len() - 1);
        }

        *persisted_floor_idx = start_idx;

        let mut messages = Vec::with_capacity(formatted_history.len() - start_idx + 2);
        messages.push(json!({
            "role": "system",
            "content": static_system_prompt
        }));

        let slice = &formatted_history[start_idx..];
        let mut total_used = sys_tokens + state_tokens;
        let mut depth_1_injected = depth_1_state_block.trim().is_empty();

        for (i, (_, role, content, cost)) in slice.iter().enumerate() {
            // Inject the Depth-1 Ephemeral State Block immediately prior to the latest turn
            if !depth_1_injected && i + 1 == slice.len() {
                messages.push(json!({
                    "role": "system",
                    "content": depth_1_state_block
                }));
                depth_1_injected = true;
            }
            messages.push(json!({
                "role": role,
                "content": content
            }));
            total_used += *cost;
        }

        (messages, total_used)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::wardrobe_fsm::BodyZone;

    #[test]
    fn test_format_wardrobe_matrix_with_tombstones() {
        let char_slots = vec![
            GarmentSlot {
                slot_id: "slot_0".to_string(),
                canonical_name: "White bodysuit".to_string(),
                noun_anchors: vec!["bodysuit".to_string()],
                body_zone: BodyZone::UpperTorsoAndBust,
                sensory_clause: Some("Form-fitting with plunging side cutouts.".to_string()),
                status: GarmentStatus::Worn,
                last_mutated_turn: 0,
            },
            GarmentSlot {
                slot_id: "slot_1".to_string(),
                canonical_name: "White gloves".to_string(),
                noun_anchors: vec!["gloves".to_string()],
                body_zone: BodyZone::ArmsAndHands,
                sensory_clause: Some("Encased in long white gloves.".to_string()),
                status: GarmentStatus::Removed,
                last_mutated_turn: 2,
            },
        ];
        let user_slots = Vec::new();

        let matrix =
            PromptBudgetAssembler::format_wardrobe_matrix("Angelica", &char_slots, "User", &user_slots);

        assert!(matrix.contains("[WORN & INTACT]:"));
        assert!(matrix.contains("White bodysuit: Form-fitting with plunging side cutouts."));
        assert!(matrix.contains("[REMOVED / NO LONGER WORN — DO NOT DESCRIBE AS WORN]:"));
        assert!(matrix.contains("White gloves -> REMOVED earlier in scene (bare arms and hands exposed)."));
    }

    #[test]
    fn test_n_minus_one_thought_pruning_and_depth_1_injection() {
        let tokenizer = TokenizerRegistry::new();
        let config = BudgetConfig::for_context_window(4096);
        let mut floor_idx = 0;

        let history = vec![
            HistoricalMessage {
                turn_index: 0,
                role: "assistant".to_string(),
                thought_content: Some("First turn thought.".to_string()),
                dialogue_content: "<thought>Embedded stale thought</thought>Hello!".to_string(),
            },
            HistoricalMessage {
                turn_index: 1,
                role: "user".to_string(),
                thought_content: None,
                dialogue_content: "How are you?".to_string(),
            },
            HistoricalMessage {
                turn_index: 2,
                role: "assistant".to_string(),
                thought_content: Some("Second turn thought.".to_string()),
                dialogue_content: "I am doing well.".to_string(),
            },
            HistoricalMessage {
                turn_index: 3,
                role: "user".to_string(),
                thought_content: None,
                dialogue_content: "Tell me more.".to_string(),
            },
        ];

        let (messages, _used) = PromptBudgetAssembler::assemble_messages(
            "default",
            &tokenizer,
            &config,
            "SYSTEM PROMPT",
            "<depth_1_state>",
            &history,
            &mut floor_idx,
        );

        let turn0_content = messages[1]["content"].as_str().unwrap();
        assert_eq!(turn0_content, "Hello!");
        assert!(!turn0_content.contains("<thought>"));

        let turn2_content = messages[3]["content"].as_str().unwrap();
        assert!(turn2_content.contains("<thought>"));
        assert!(turn2_content.contains("Second turn thought."));

        assert_eq!(messages[4]["role"].as_str().unwrap(), "system");
        assert_eq!(messages[4]["content"].as_str().unwrap(), "<depth_1_state>");

        assert_eq!(messages[5]["role"].as_str().unwrap(), "user");
        assert_eq!(messages[5]["content"].as_str().unwrap(), "Tell me more.");
    }

    #[test]
    fn test_empty_history_still_injects_depth_1_state() {
        let tokenizer = TokenizerRegistry::new();
        let config = BudgetConfig::for_context_window(4096);
        let mut floor_idx = 0;

        let (messages, used) = PromptBudgetAssembler::assemble_messages(
            "default",
            &tokenizer,
            &config,
            "SYSTEM",
            "<live_scene_state/>",
            &[],
            &mut floor_idx,
        );

        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0]["content"], "SYSTEM");
        assert_eq!(messages[1]["content"], "<live_scene_state/>");
        assert!(used > 0);
    }

    #[test]
    fn test_tokenizer_cjk_and_stride_eviction() {
        let tokenizer = TokenizerRegistry::new();
        let en = tokenizer.count_tokens("default", "Hello world this is a test.");
        let jp = tokenizer.count_tokens("default", "こんにちは世界、これはテストです。");
        assert!(jp > en, "CJK characters should estimate more tokens than short ASCII");

        let config = BudgetConfig {
            context_limit: 1024,
            reserved_output: 512,
            max_lore_tokens: 128,
            eviction_stride_turns: 2,
        };
        let mut floor_idx = 0;
        let history: Vec<HistoricalMessage> = (0..12)
            .map(|i| HistoricalMessage {
                turn_index: i,
                role: if i % 2 == 0 { "user" } else { "assistant" }.to_string(),
                thought_content: None,
                dialogue_content: "A reasonably long message for budget eviction testing ".repeat(5),
            })
            .collect();

        let (messages, used) = PromptBudgetAssembler::assemble_messages(
            "default",
            &tokenizer,
            &config,
            "SYSTEM",
            "<state/>",
            &history,
            &mut floor_idx,
        );

        assert!(floor_idx > 0);
        assert!(used <= 1024 - 512);
        assert!(messages.last().unwrap()["content"].as_str().unwrap().contains("budget eviction"));
    }
}
