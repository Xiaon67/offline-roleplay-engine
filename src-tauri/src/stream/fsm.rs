use regex::Regex;
use serde::Serialize;
use std::sync::OnceLock;
use std::time::Instant;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "event", content = "data")]
pub enum StreamIpcEvent {
    ThoughtDelta { text: String },
    ThoughtComplete { duration_ms: u64, extracted_mood: Option<String> },
    DialogueDelta { text: String },
    TurnComplete { message_id: Uuid, token_usage: TokenBudgetReport },
    StreamError { reason: String },
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct TokenBudgetReport {
    pub system_tokens: usize,
    pub persona_tokens: usize,
    pub human_tokens: usize,
    pub archival_tokens: usize,
    pub dialogue_tokens: usize,
    pub generated_tokens: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum FsmState {
    PreThought,
    MatchingOpenTag,
    InThought,
    MatchingCloseTag,
    InDialogue,
}

pub struct DualStreamParser {
    state: FsmState,
    tag_buf: String,
    pub thought_accum: String,
    pub raw_thought_accum: String,
    pub dialogue_accum: String,
    pub raw_dialogue_accum: String,
    pub extracted_mood: Option<String>,
    thought_bytes_seen: usize,
    max_thought_bytes: usize,
    pub turn_ended: bool,
    dialogue_holdback: String,
    thought_holdback: String,
    thought_started_at: Option<Instant>,
    thought_completed_emitted: bool,
}

const SPECIAL_TURN_MARKERS_LOWER: &[&str] = &[
    "<|turn>",
    "<|turn>user",
    "<|turn>model",
    "<start_of_turn>",
    "<end_of_turn>",
    "<|im_start|>",
    "<|im_end|>",
    "<|eot_id|>",
    "<|eot|>",
    "<|end_of_text|>",
    "</s>",
    "\n<|turn>",
    "\n<start_of_turn>",
    "\n<|im_start|>",
];

const ROLE_TURN_MARKERS: &[&str] = &[
    "\nUser:",
    "\nuser:",
    "\nUSER:",
    "\n[User]:",
    "\n[user]:",
    "\nHuman:",
    "\nhuman:",
    "\n[Human]:",
];

const OPEN_THOUGHT_TAGS: &[&str] = &["<thought>", "<think>", "<thinking>"];
const CLOSE_THOUGHT_TAGS: &[&str] = &[
    "</thought>",
    "</think>",
    "</thinking>",
    "</thought]",
    "</think]",
    "</thinking]",
];

fn re_state_patch() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"(?i)STATE_PATCH:\s*(?:\[[^\]]*\]|[^\n\r]*)"#).expect("valid state_patch regex")
    })
}

fn re_memory_op() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"(?im)(?:\[MEMORY_OP:\s*[^\]]*\]|^\s*MEMORY_OP:\s*[^\n\r]*|MEMORY_OP:\s*(?:\[[^\]]*\]|[^\n\r]*))"#)
            .expect("valid memory_op regex")
    })
}

fn re_inline_state_tag() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"(?i)\[(?:attire|clothing|outfit|mood|scene|trust_delta|posture)\s*=[^\]]*\]"#)
            .expect("valid inline state tag regex")
    })
}

fn re_attire_tag() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"(?im)^\s*@ATTIRE:[^\n\r]*\r?\n?|@ATTIRE:\s*[^<\n\r]+"#)
            .expect("valid attire tag regex")
    })
}

fn re_thought_block() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?is)<(?:think|thought|thinking)>([\s\S]*?)</(?:think|thought|thinking)[>\]]")
            .expect("valid thought block regex")
    })
}

fn re_stray_thought_tag() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)</?(?:think|thought|thinking)[>\]]").expect("valid stray thought tag regex")
    })
}

fn strip_preamble(text: &str) -> String {
    let trimmed = text.trim_start();
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("then the narrative:") {
        let rest = trimmed["then the narrative:".len()..].trim_start();
        if !rest.is_empty() {
            return rest.to_string();
        }
    } else if lower.starts_with("then the narrative") {
        let rest = trimmed["then the narrative".len()..].trim_start();
        if !rest.is_empty() {
            return rest.to_string();
        }
    } else if lower.starts_with("thinking process:") || lower.starts_with("thinking process") {
        if let Some(pos) = trimmed.find(|c| c == '*' || c == '"') {
            let rest = trimmed[pos..].trim_start();
            if !rest.is_empty() {
                return rest.to_string();
            }
        }
    }
    text.to_string()
}

fn re_mood_extract() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"(?i)\bmood\s*=\s*"([^"]+)""#).expect("valid mood extract regex")
    })
}

fn find_earliest_turn_marker(text: &str) -> Option<usize> {
    let lower = text.to_ascii_lowercase();
    let mut earliest: Option<usize> = None;

    for marker in SPECIAL_TURN_MARKERS_LOWER {
        if let Some(pos) = lower.find(marker) {
            // Note: ASCII-lowercasing preserves byte offsets for ASCII characters;
            // verify char boundary before accepting.
            if text.is_char_boundary(pos) {
                earliest = Some(earliest.map_or(pos, |prev| prev.min(pos)));
            }
        }
    }

    for marker in ROLE_TURN_MARKERS {
        if let Some(pos) = text.find(marker) {
            earliest = Some(earliest.map_or(pos, |prev| prev.min(pos)));
        }
    }

    earliest
}

fn find_partial_marker_prefix(s: &str) -> usize {
    if s.is_empty() {
        return 0;
    }

    const CANDIDATES: &[&str] = &[
        "<|turn",
        "<start_of_turn",
        "<end_of_turn",
        "<|im_start",
        "<|im_end",
        "<|eot_id",
        "<|eot",
        "<|end_of_text",
        "</s",
        "<thought>",
        "<think>",
        "<thinking>",
        "</thought>",
        "</think>",
        "</thinking>",
        "state_patch:",
        "\nstate_patch:",
        "memory_op:",
        "\nmemory_op:",
        "[memory_op:",
        "@attire:",
        "\n@attire:",
        "\nuser:",
        "\n[user]:",
        "\nhuman:",
        "\n[human]:",
    ];

    let max_check = 32;
    let start_idx = if s.len() <= max_check {
        0
    } else {
        let mut idx = s.len() - max_check;
        while idx < s.len() && !s.is_char_boundary(idx) {
            idx += 1;
        }
        idx
    };

    let tail = &s[start_idx..];

    for (char_offset, ch) in tail.char_indices() {
        let suffix = &tail[char_offset..];
        if !suffix.is_ascii() {
            continue;
        }
        let suffix_lower = suffix.to_ascii_lowercase();

        if ch == '<' {
            for cand in CANDIDATES {
                if cand.starts_with('<') && cand.starts_with(&suffix_lower) {
                    return start_idx + char_offset;
                }
            }
        } else if ch == '@' || suffix_lower.starts_with("state") || suffix_lower.starts_with("memory") {
            for cand in CANDIDATES {
                if (cand.starts_with('@') || cand.starts_with("state") || cand.starts_with("memory"))
                    && cand.starts_with(&suffix_lower)
                {
                    return start_idx + char_offset;
                }
            }
        } else if ch == '[' && suffix_lower.len() >= 2 {
            if "[memory_op:".starts_with(&suffix_lower) {
                return start_idx + char_offset;
            }
        } else if ch == '\n' && suffix_lower.len() >= 2 {
            for cand in CANDIDATES {
                if cand.starts_with('\n') && cand.starts_with(&suffix_lower) {
                    // Avoid holding back common English words after newlines like "\nunder" or "\nupon"
                    if (cand.contains("user") || cand.contains("human")) && suffix_lower.len() < 4 {
                        continue;
                    }
                    return start_idx + char_offset;
                }
            }
        }
    }

    s.len()
}

fn find_partial_attire_prefix(s: &str) -> usize {
    if s.is_empty() {
        return 0;
    }
    let max_check = 12;
    let start_idx = if s.len() <= max_check {
        0
    } else {
        let mut idx = s.len() - max_check;
        while idx < s.len() && !s.is_char_boundary(idx) {
            idx += 1;
        }
        idx
    };
    let tail = &s[start_idx..];
    for (char_offset, ch) in tail.char_indices() {
        if ch == '@' || ch == '\n' {
            let suffix = &tail[char_offset..];
            if suffix.is_ascii() {
                let lower = suffix.to_ascii_lowercase();
                if "@attire:".starts_with(&lower) || (lower.len() >= 2 && "\n@attire:".starts_with(&lower)) {
                    return start_idx + char_offset;
                }
            }
        }
    }
    s.len()
}

/// Strips `@ATTIRE:...` tags cleanly from text (used for thought stream & accum).
fn strip_attire_tags(text: &str) -> String {
    re_attire_tag().replace_all(text, "").to_string()
}

/// Strips inline `STATE_PATCH:`, `MEMORY_OP:`, `[attire=...]`, `@ATTIRE:` and residual tags.
fn strip_telemetry_from_dialogue(text: &str) -> String {
    let mut out = re_state_patch().replace_all(text, "").into_owned();
    out = re_memory_op().replace_all(&out, "").into_owned();
    out = re_inline_state_tag().replace_all(&out, "").into_owned();
    out = re_attire_tag().replace_all(&out, "").into_owned();
    out
}

/// Comprehensive sanitizer for roleplay dialogue output:
/// 1. Truncates any hallucinated multi-turn output (e.g. `<|turn>user`, `<start_of_turn>`, `User:`, etc.)
/// 2. Completely strips any `STATE_PATCH:`, `MEMORY_OP:`, `@ATTIRE:`, or `[attire="..."]` codes from dialogue
/// 3. Cleans stray thinking tags, trailing metadata, and unbalanced whitespace at truncation points
pub fn sanitize_roleplay_output(text: &str) -> String {
    let mut out = text.to_string();

    if let Some(earliest_cut) = find_earliest_turn_marker(&out) {
        if earliest_cut < out.len() && out.is_char_boundary(earliest_cut) {
            out.truncate(earliest_cut);
        }
    }

    out = strip_telemetry_from_dialogue(&out);
    out = re_thought_block().replace_all(&out, "").into_owned();
    out = re_stray_thought_tag().replace_all(&out, "").into_owned();

    let cleaned_preamble = strip_preamble(&out);
    if !cleaned_preamble.trim().is_empty() {
        out = cleaned_preamble;
    }

    out.trim().to_string()
}

impl DualStreamParser {
    pub fn new(max_thought_bytes: usize) -> Self {
        Self {
            state: FsmState::PreThought,
            tag_buf: String::with_capacity(16),
            thought_accum: String::with_capacity(512),
            raw_thought_accum: String::with_capacity(512),
            dialogue_accum: String::with_capacity(2048),
            raw_dialogue_accum: String::with_capacity(2048),
            extracted_mood: None,
            thought_bytes_seen: 0,
            max_thought_bytes,
            turn_ended: false,
            dialogue_holdback: String::new(),
            thought_holdback: String::new(),
            thought_started_at: None,
            thought_completed_emitted: false,
        }
    }

    fn mark_thought_started(&mut self) {
        if self.thought_started_at.is_none() {
            self.thought_started_at = Some(Instant::now());
        }
    }

    fn update_extracted_mood(&mut self) {
        if let Some(cap) = re_mood_extract().captures(&self.raw_thought_accum) {
            if let Some(m) = cap.get(1) {
                let mood = m.as_str().trim();
                if !mood.is_empty() {
                    self.extracted_mood = Some(mood.to_string());
                }
            }
        }
    }

    fn build_thought_complete_event(&mut self) -> StreamIpcEvent {
        self.update_extracted_mood();
        self.thought_completed_emitted = true;
        let duration_ms = self
            .thought_started_at
            .map(|t| t.elapsed().as_millis() as u64)
            .unwrap_or(0);
        StreamIpcEvent::ThoughtComplete {
            duration_ms,
            extracted_mood: self.extracted_mood.clone(),
        }
    }

    fn strip_complete_tagged_spans(text: &mut String, holdback: &mut String, tag_lower: &str, stop_at_bracket: bool) {
        loop {
            // Find case-insensitive ASCII tag without altering non-ASCII byte indices
            let found_pos = text
                .char_indices()
                .find(|&(idx, _)| {
                    let slice = &text[idx..];
                    slice.len() >= tag_lower.len()
                        && slice.is_char_boundary(tag_lower.len())
                        && slice[..tag_lower.len()].eq_ignore_ascii_case(tag_lower)
                })
                .map(|(idx, _)| idx);

            let Some(start) = found_pos else { break };
            let after = &text[start..];
            let after_tag = after[tag_lower.len()..].trim_start();

            let close_offset = if stop_at_bracket && after_tag.starts_with('[') {
                after.find(']').map(|p| p + 1)
            } else if let Some(nl) = after.find('\n') {
                Some(nl + 1)
            } else if tag_lower == "@attire:" {
                after.find('<')
            } else {
                None
            };

            if let Some(end_rel) = close_offset {
                let mut end_idx = start + end_rel;
                while end_idx < text.len() && !text.is_char_boundary(end_idx) {
                    end_idx += 1;
                }
                let before = &text[..start];
                let remainder = &text[end_idx..];
                *text = format!("{}{}", before, remainder);
            } else {
                // Still streaming the tag line/block; hold it back
                *holdback = text[start..].to_string();
                text.truncate(start);
                break;
            }
        }
    }

    /// Process incoming thought text, stripping `@ATTIRE:` from live ThoughtDelta while
    /// preserving the raw directive in `raw_thought_accum`.
    fn process_thought_chunk(&mut self, chunk: &str) -> Vec<StreamIpcEvent> {
        if chunk.is_empty() {
            return Vec::new();
        }
        self.mark_thought_started();
        self.raw_thought_accum.push_str(chunk);
        self.update_extracted_mood();

        let mut text = if self.thought_holdback.is_empty() {
            chunk.to_string()
        } else {
            let combined = format!("{}{}", self.thought_holdback, chunk);
            self.thought_holdback.clear();
            combined
        };

        Self::strip_complete_tagged_spans(&mut text, &mut self.thought_holdback, "@attire:", false);

        let partial_idx = find_partial_attire_prefix(&text);
        if partial_idx < text.len() && text.is_char_boundary(partial_idx) {
            self.thought_holdback.push_str(&text[partial_idx..]);
            text.truncate(partial_idx);
        }

        if text.is_empty() {
            Vec::new()
        } else {
            self.thought_accum.push_str(&text);
            vec![StreamIpcEvent::ThoughtDelta { text }]
        }
    }

    /// Process incoming dialogue text while filtering STATE_PATCH / MEMORY_OP / @ATTIRE and truncating turn markers.
    fn process_dialogue_chunk(&mut self, chunk: &str) -> Vec<StreamIpcEvent> {
        if self.turn_ended || chunk.is_empty() {
            return Vec::new();
        }

        let mut text = if self.dialogue_holdback.is_empty() {
            chunk.to_string()
        } else {
            let combined = format!("{}{}", self.dialogue_holdback, chunk);
            self.dialogue_holdback.clear();
            combined
        };

        // 1. Check for turn boundary markers
        if let Some(pos) = find_earliest_turn_marker(&text) {
            if text.is_char_boundary(pos) {
                text.truncate(pos);
            }
            self.turn_ended = true;
        }

        // Hold back trailing partial marker prefixes before committing raw vs cleaned
        let mut held_tail = String::new();
        if !self.turn_ended {
            let partial_idx = find_partial_marker_prefix(&text);
            if partial_idx < text.len() && text.is_char_boundary(partial_idx) {
                held_tail = text[partial_idx..].to_string();
                text.truncate(partial_idx);
            }
        }

        // Preserve raw dialogue (bounded to the current turn, before stripping telemetry)
        if !text.is_empty() {
            self.raw_dialogue_accum.push_str(&text);
        }

        // 2. Strip STATE_PATCH:, [MEMORY_OP:], MEMORY_OP:, and @ATTIRE: blocks during streaming
        Self::strip_complete_tagged_spans(&mut text, &mut self.dialogue_holdback, "state_patch:", true);
        Self::strip_complete_tagged_spans(&mut text, &mut self.dialogue_holdback, "[memory_op:", true);
        Self::strip_complete_tagged_spans(&mut text, &mut self.dialogue_holdback, "memory_op:", true);
        Self::strip_complete_tagged_spans(&mut text, &mut self.dialogue_holdback, "@attire:", false);

        // If a strip_complete_tagged_spans call held back an unclosed tag from `text`,
        // undo its addition from raw_dialogue_accum so finish() won't double-append it.
        if !self.dialogue_holdback.is_empty() && self.raw_dialogue_accum.ends_with(&self.dialogue_holdback) {
            let new_len = self.raw_dialogue_accum.len() - self.dialogue_holdback.len();
            self.raw_dialogue_accum.truncate(new_len);
        }

        // Re-append held_tail into dialogue_holdback
        if !held_tail.is_empty() {
            if self.dialogue_holdback.is_empty() {
                self.dialogue_holdback = held_tail;
            } else {
                self.dialogue_holdback.push_str(&held_tail);
            }
        }

        // Strip any stray complete <thought>/<think>/<thinking> tags in dialogue
        text = re_stray_thought_tag().replace_all(&text, "").into_owned();

        if text.is_empty() {
            Vec::new()
        } else {
            self.dialogue_accum.push_str(&text);
            vec![StreamIpcEvent::DialogueDelta { text }]
        }
    }

    fn flush_thought_holdback(&mut self, events: &mut Vec<StreamIpcEvent>) {
        if !self.thought_holdback.is_empty() {
            let leftover = std::mem::take(&mut self.thought_holdback);
            let cleaned = strip_attire_tags(&leftover);
            if !cleaned.is_empty() {
                self.thought_accum.push_str(&cleaned);
                events.push(StreamIpcEvent::ThoughtDelta { text: cleaned });
            }
        }
    }

    /// Feed a string chunk from the SSE stream and collect emitted IPC events
    pub fn feed_chunk(&mut self, chunk: &str) -> Vec<StreamIpcEvent> {
        if chunk.is_empty() || self.turn_ended {
            return Vec::new();
        }

        // Fast-path 1: PreThought non-empty non-tag chunk transitions straight to InDialogue
        if self.state == FsmState::PreThought {
            let trimmed = chunk.trim_start();
            if trimmed.is_empty() {
                // Leading whitespace only: stay in PreThought until real content or '<' arrives
                return Vec::new();
            }
            if !trimmed.starts_with('<') {
                self.state = FsmState::InDialogue;
                return self.process_dialogue_chunk(trimmed);
            }
        }

        // Fast-path 2: Already in dialogue with no pending tag buffer
        if self.state == FsmState::InDialogue && self.tag_buf.is_empty() {
            return self.process_dialogue_chunk(chunk);
        }

        // Fast-path 3: InThought with no pending tag buffer, no '<', and within thought budget
        if self.state == FsmState::InThought
            && self.tag_buf.is_empty()
            && !chunk.contains('<')
            && (self.thought_bytes_seen + chunk.len() <= self.max_thought_bytes)
        {
            self.thought_bytes_seen += chunk.len();
            return self.process_thought_chunk(chunk);
        }

        let mut events = Vec::new();
        let mut iter = chunk.char_indices().peekable();

        while let Some((idx, ch)) = iter.next() {
            if self.turn_ended {
                break;
            }
            match self.state {
                FsmState::PreThought => {
                    if ch.is_whitespace() {
                        continue;
                    } else if ch == '<' {
                        self.tag_buf.clear();
                        self.tag_buf.push(ch);
                        self.state = FsmState::MatchingOpenTag;
                    } else {
                        self.state = FsmState::InDialogue;
                        let rest = &chunk[idx..];
                        let mut evs = self.process_dialogue_chunk(rest);
                        events.append(&mut evs);
                        break;
                    }
                }
                FsmState::MatchingOpenTag => {
                    self.tag_buf.push(ch);
                    let lower = self.tag_buf.to_ascii_lowercase();

                    if OPEN_THOUGHT_TAGS.contains(&lower.as_str()) {
                        self.tag_buf.clear();
                        self.state = FsmState::InThought;
                        self.mark_thought_started();
                    } else if !OPEN_THOUGHT_TAGS.iter().any(|t| t.starts_with(&lower)) {
                        if ch == '<' && self.tag_buf.len() > 1 {
                            // Flush everything before the new '<' to dialogue, restart open tag match
                            let before_len = self.tag_buf.len() - 1;
                            let flushed = self.tag_buf[..before_len].to_string();
                            self.tag_buf.clear();
                            self.tag_buf.push('<');
                            self.state = FsmState::InDialogue;
                            let mut evs = self.process_dialogue_chunk(&flushed);
                            events.append(&mut evs);
                            if !self.turn_ended {
                                self.state = FsmState::MatchingOpenTag;
                            }
                        } else {
                            let flushed = std::mem::take(&mut self.tag_buf);
                            self.state = FsmState::InDialogue;
                            let mut evs = self.process_dialogue_chunk(&flushed);
                            events.append(&mut evs);
                        }
                    }
                }
                FsmState::InThought => {
                    self.thought_bytes_seen += ch.len_utf8();
                    if ch == '<' {
                        self.tag_buf.clear();
                        self.tag_buf.push(ch);
                        self.state = FsmState::MatchingCloseTag;
                    } else if self.thought_bytes_seen > self.max_thought_bytes
                        && (ch == '*' || ch == '"')
                        && (self.thought_accum.ends_with("\n\n") || self.thought_holdback.ends_with("\n\n"))
                    {
                        self.flush_thought_holdback(&mut events);
                        let complete_ev = self.build_thought_complete_event();
                        events.push(complete_ev);
                        self.state = FsmState::InDialogue;
                        let rest = &chunk[idx..];
                        let mut evs = self.process_dialogue_chunk(rest);
                        events.append(&mut evs);
                        break;
                    } else {
                        let mut buf = [0u8; 4];
                        let s = ch.encode_utf8(&mut buf);
                        let mut evs = self.process_thought_chunk(s);
                        events.append(&mut evs);
                    }
                }
                FsmState::MatchingCloseTag => {
                    self.tag_buf.push(ch);
                    let lower = self.tag_buf.to_ascii_lowercase();

                    if CLOSE_THOUGHT_TAGS.contains(&lower.as_str()) {
                        self.tag_buf.clear();
                        self.flush_thought_holdback(&mut events);
                        let complete_ev = self.build_thought_complete_event();
                        events.push(complete_ev);
                        self.state = FsmState::InDialogue;
                    } else if !CLOSE_THOUGHT_TAGS.iter().any(|t| t.starts_with(&lower)) {
                        if ch == '<' && self.tag_buf.len() > 1 {
                            let before_len = self.tag_buf.len() - 1;
                            let flushed = self.tag_buf[..before_len].to_string();
                            self.tag_buf.clear();
                            self.tag_buf.push('<');
                            let mut evs = self.process_thought_chunk(&flushed);
                            events.append(&mut evs);
                        } else {
                            let flushed = std::mem::take(&mut self.tag_buf);
                            self.state = FsmState::InThought;
                            let mut evs = self.process_thought_chunk(&flushed);
                            events.append(&mut evs);
                        }
                    }
                }
                FsmState::InDialogue => {
                    let rest = &chunk[idx..];
                    let mut evs = self.process_dialogue_chunk(rest);
                    events.append(&mut evs);
                    break;
                }
            }
        }

        events
    }

    pub fn finish(&mut self) -> Vec<StreamIpcEvent> {
        let mut events = Vec::new();

        if self.turn_ended {
            self.dialogue_holdback.clear();
            self.tag_buf.clear();
        } else {
            if !self.dialogue_holdback.is_empty() {
                let left = std::mem::take(&mut self.dialogue_holdback);
                let raw_left = match find_earliest_turn_marker(&left) {
                    Some(pos) if left.is_char_boundary(pos) => &left[..pos],
                    _ => left.as_str(),
                };
                self.raw_dialogue_accum.push_str(raw_left);
                let cleaned = sanitize_roleplay_output(&left);
                if !cleaned.is_empty() {
                    self.dialogue_accum.push_str(&cleaned);
                    events.push(StreamIpcEvent::DialogueDelta { text: cleaned });
                }
            }

            if !self.tag_buf.is_empty() {
                let flushed = std::mem::take(&mut self.tag_buf);
                match self.state {
                    FsmState::InThought | FsmState::MatchingCloseTag => {
                        let mut evs = self.process_thought_chunk(&flushed);
                        events.append(&mut evs);
                    }
                    _ => {
                        self.raw_dialogue_accum.push_str(&flushed);
                        let cleaned = sanitize_roleplay_output(&flushed);
                        if !cleaned.is_empty() {
                            self.dialogue_accum.push_str(&cleaned);
                            events.push(StreamIpcEvent::DialogueDelta { text: cleaned });
                        }
                    }
                }
            }
        }

        self.flush_thought_holdback(&mut events);

        if matches!(self.state, FsmState::InThought | FsmState::MatchingCloseTag) {
            self.state = FsmState::InDialogue;
            if !self.thought_completed_emitted {
                let complete_ev = self.build_thought_complete_event();
                events.push(complete_ev);
            }
        }

        // Failsafe: If dialogue_accum is empty but thought_accum has unclosed narrative prose
        if !self.turn_ended
            && self.dialogue_accum.trim().is_empty()
            && !self.thought_accum.trim().is_empty()
        {
            let narrative_start = self
                .thought_accum
                .find("\n\n*")
                .or_else(|| self.thought_accum.find("\n\n\""))
                .map(|i| i + 2)
                .or_else(|| {
                    self.thought_accum
                        .find("\n*")
                        .or_else(|| self.thought_accum.find("\n\""))
                        .map(|i| i + 1)
                })
                .or_else(|| self.thought_accum.find(|c| c == '*' || c == '"'));

            if let Some(idx) = narrative_start {
                let narrative = self.thought_accum[idx..].to_string();
                self.thought_accum.truncate(idx);
                self.raw_dialogue_accum = narrative.clone();
                let cleaned = sanitize_roleplay_output(&narrative);
                if !cleaned.is_empty() {
                    self.dialogue_accum = cleaned.clone();
                    events.push(StreamIpcEvent::DialogueDelta { text: cleaned });
                }
            }
        }

        self.sanitize_accumulated();
        events
    }

    /// Feed direct reasoning tokens (from LM Studio / Ollama `reasoning_content` SSE field)
    pub fn feed_reasoning(&mut self, reasoning: &str) -> Vec<StreamIpcEvent> {
        if reasoning.is_empty() {
            return Vec::new();
        }
        self.state = FsmState::InThought;
        self.mark_thought_started();
        self.thought_bytes_seen += reasoning.len();
        self.process_thought_chunk(reasoning)
    }

    /// Complete thought state if currently processing reasoning tokens
    pub fn end_thought_if_active(&mut self) -> Vec<StreamIpcEvent> {
        let mut events = Vec::new();
        if matches!(self.state, FsmState::InThought | FsmState::MatchingCloseTag) {
            self.flush_thought_holdback(&mut events);
            self.state = FsmState::InDialogue;
            if !self.thought_completed_emitted {
                let complete_ev = self.build_thought_complete_event();
                events.push(complete_ev);
            }
        }
        events
    }

    pub fn sanitize_accumulated(&mut self) {
        if self.dialogue_accum.contains("<think")
            || self.dialogue_accum.contains("<thought")
            || self.dialogue_accum.contains("</think")
            || self.dialogue_accum.contains("</thought")
        {
            for cap in re_thought_block().captures_iter(&self.dialogue_accum) {
                if let Some(m) = cap.get(1) {
                    let raw_inner = m.as_str().trim();
                    if !raw_inner.is_empty() {
                        if !self.raw_thought_accum.is_empty() {
                            self.raw_thought_accum.push_str("\n\n");
                        }
                        self.raw_thought_accum.push_str(raw_inner);

                        let clean_inner = strip_attire_tags(raw_inner);
                        if !clean_inner.trim().is_empty() {
                            if !self.thought_accum.is_empty() {
                                self.thought_accum.push_str("\n\n");
                            }
                            self.thought_accum.push_str(clean_inner.trim());
                        }
                    }
                }
            }
        }

        self.dialogue_accum = sanitize_roleplay_output(&self.dialogue_accum);
        self.thought_accum = strip_attire_tags(&self.thought_accum);
        self.update_extracted_mood();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fsm_split_chunks() {
        let mut parser = DualStreamParser::new(500);
        let chunks = vec![
            "<th",
            "ought>",
            "SUBTEXT: testing subtext\n",
            "</th",
            "ought>",
            "*She looks ",
            "up.* \"Hello.\"",
        ];

        for chunk in chunks {
            parser.feed_chunk(chunk);
        }
        parser.finish();

        assert_eq!(parser.thought_accum, "SUBTEXT: testing subtext\n");
        assert_eq!(parser.dialogue_accum, "*She looks up.* \"Hello.\"");
    }

    #[test]
    fn test_fsm_think_tag() {
        let mut parser = DualStreamParser::new(500);
        let chunks = vec![
            "<think>Analyzing user input...</think>",
            "*Nods gently.* \"Understood.\"",
        ];

        for chunk in chunks {
            parser.feed_chunk(chunk);
        }
        parser.finish();

        assert_eq!(parser.thought_accum, "Analyzing user input...");
        assert_eq!(parser.dialogue_accum, "*Nods gently.* \"Understood.\"");
    }

    #[test]
    fn test_fsm_leading_whitespace_before_thought_tag() {
        let mut parser = DualStreamParser::new(2048);
        let chunks = vec!["   \n  ", "<thought>", "Quiet check", "</thought>\n", "\"Hi.\""];
        for chunk in chunks {
            parser.feed_chunk(chunk);
        }
        parser.finish();

        assert_eq!(parser.thought_accum, "Quiet check");
        assert_eq!(parser.dialogue_accum, "\"Hi.\"");
    }

    #[test]
    fn test_fsm_nested_angle_bracket_before_close_tag() {
        let mut parser = DualStreamParser::new(2048);
        let chunks = vec![
            "<thought>1 < 2 <</thought>",
            "\"Valid dialogue.\"",
        ];
        for chunk in chunks {
            parser.feed_chunk(chunk);
        }
        parser.finish();

        assert_eq!(parser.thought_accum, "1 < 2 <");
        assert_eq!(parser.dialogue_accum, "\"Valid dialogue.\"");
    }

    #[test]
    fn test_fsm_utf8_in_partial_open_tag() {
        let mut parser = DualStreamParser::new(2048);
        let chunks = vec!["<", "élan>", " *She bows.*"];
        for chunk in chunks {
            parser.feed_chunk(chunk);
        }
        parser.finish();

        assert!(!parser.dialogue_accum.contains('\u{FFFD}'));
        assert!(parser.dialogue_accum.contains("<élan>"));
    }

    #[test]
    fn test_fsm_strips_state_patch_and_truncates_multi_turn() {
        let mut parser = DualStreamParser::new(500);
        let raw = "\"You will pay for this!\" she screamed. \"You do NOT decide anything!\"\n\nSTATE_PATCH: [attire=\"lewd, strapless, skin-baring, micro-skirted/sheer\"] <|turn>user\n\"Why are you fighting me? It's just clothes.\"\n<|turn>model\n*The dismissive tone of your voice was the final insult.*";

        parser.feed_chunk(raw);
        parser.finish();

        assert_eq!(
            parser.dialogue_accum.trim(),
            "\"You will pay for this!\" she screamed. \"You do NOT decide anything!\""
        );
        assert!(parser.turn_ended);
        assert!(!parser.dialogue_accum.contains("STATE_PATCH"));
        assert!(!parser.dialogue_accum.contains("<|turn"));
        assert!(!parser.dialogue_accum.contains("Why are you fighting me"));
    }

    #[test]
    fn test_fsm_strips_memory_op_and_multiple_state_patches_across_chunks() {
        let mut parser = DualStreamParser::new(500);
        let chunks = vec![
            "*She smiles.* MEMORY_O",
            "P: [FACT: Found the key]\n",
            "STATE_PATCH: [mood=\"Warm\"] ",
            "\"Let's go.\"\nSTATE_PATCH: [scene=\"Hall\"]",
        ];
        for chunk in chunks {
            parser.feed_chunk(chunk);
        }
        parser.finish();

        assert!(!parser.dialogue_accum.contains("MEMORY_OP"));
        assert!(!parser.dialogue_accum.contains("STATE_PATCH"));
        assert!(parser.dialogue_accum.contains("*She smiles.*"));
        assert!(parser.dialogue_accum.contains("\"Let's go.\""));
    }

    #[test]
    fn test_fsm_strips_attire_tag_from_dialogue_and_thought() {
        let mut parser = DualStreamParser::new(500);
        let chunks = vec![
            "<thought>She seems distracted.\n@ATTIRE: char.T-shirt=worn | char.skirt=worn | char.inner_clothing=wet(crotch) | char.skin=sweaty</thought>\n",
            "*She sighs softly and crosses her arms.* \"Is everything alright?\"\n@ATTIRE: char.jacket=removed",
        ];

        for chunk in chunks {
            parser.feed_chunk(chunk);
        }
        parser.finish();

        assert_eq!(parser.thought_accum.trim(), "She seems distracted.");
        assert!(parser.raw_thought_accum.contains("@ATTIRE:"));
        assert_eq!(
            parser.dialogue_accum.trim(),
            "*She sighs softly and crosses her arms.* \"Is everything alright?\""
        );
        assert!(parser.raw_dialogue_accum.contains("@ATTIRE: char.jacket=removed"));
        assert!(!parser.thought_accum.contains("@ATTIRE"));
        assert!(!parser.dialogue_accum.contains("@ATTIRE"));
    }

    #[test]
    fn test_fsm_extracts_mood_on_thought_complete() {
        let mut parser = DualStreamParser::new(2048);
        let mut events = parser.feed_chunk(
            "<thought>She is amused.\nSTATE_PATCH: [scene=\"Garden\", mood=\"Playful\"]</thought>\"Hello!\"",
        );
        events.extend(parser.finish());

        let mood = events.iter().find_map(|ev| match ev {
            StreamIpcEvent::ThoughtComplete { extracted_mood, .. } => extracted_mood.clone(),
            _ => None,
        });
        assert_eq!(mood.as_deref(), Some("Playful"));
    }

    #[test]
    fn test_fsm_unclosed_thought_rescue_prefers_paragraph_narrative() {
        let mut parser = DualStreamParser::new(2048);
        parser.feed_chunk("<thought>She recalled him saying \"stay\".\n\n*She stepped forward.* \"I'm ready.\"");
        parser.finish();

        assert!(parser.thought_accum.contains("saying \"stay\"."));
        assert_eq!(parser.dialogue_accum, "*She stepped forward.* \"I'm ready.\"");
    }

    #[test]
    fn test_fsm_utf8_multibyte_boundary_safety() {
        let mut parser = DualStreamParser::new(500);
        let chunks = vec![
            "“Hello… ” she whispered—her eyes glowing with mystery ✨. ",
            "「私はここにいます」—she stepped closer. ",
            "STATE_PATCH: [mood=\"calm ✨\"] <|tur",
        ];

        for chunk in chunks {
            parser.feed_chunk(chunk);
        }
        parser.finish();

        assert!(!parser.dialogue_accum.contains("STATE_PATCH"));
        assert!(parser.dialogue_accum.contains("✨"));
        assert!(parser.dialogue_accum.contains("「私はここにいます」"));
    }

    #[test]
    fn test_newline_chunks_not_held_back() {
        let mut parser = DualStreamParser::new(16384);
        let chunks = vec![
            "First paragraph of dialogue.\n\n",
            "Second paragraph starts right here.\n",
            "Third paragraph finishes here.",
        ];

        for chunk in chunks {
            let evs = parser.feed_chunk(chunk);
            assert!(!evs.is_empty(), "Chunk with newline should emit immediately");
        }
        parser.finish();

        assert_eq!(
            parser.dialogue_accum,
            "First paragraph of dialogue.\n\nSecond paragraph starts right here.\nThird paragraph finishes here."
        );
    }

    #[test]
    fn test_fsm_reasoning_stream_and_bracket_safety() {
        let mut parser = DualStreamParser::new(2048);
        let mut evs = parser.feed_reasoning("Thinking about next move.");
        evs.extend(parser.end_thought_if_active());
        evs.extend(parser.feed_chunk("STATE_PATCH: mood=happy\n[She smiles] \"Hi!\""));
        evs.extend(parser.finish());

        assert_eq!(parser.thought_accum, "Thinking about next move.");
        assert_eq!(parser.dialogue_accum, "[She smiles] \"Hi!\"");
        assert!(evs.iter().any(|e| matches!(e, StreamIpcEvent::ThoughtComplete { .. })));
    }
}
