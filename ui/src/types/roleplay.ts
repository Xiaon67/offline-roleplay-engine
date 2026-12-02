export interface ErrorDetails {
  timestamp: string;
  action: string;
  endpoint: string;
  model: string;
  rawError: string;
  suggestion: string;
  showTechnical?: boolean;
}

export interface Message {
  id: string;
  role: 'user' | 'assistant';
  turnIndex?: number;
  thought?: string;
  thoughtDurationMs?: number;
  dialogue: string;
  swipes?: string[];
  swipeThoughts?: string[];
  currentSwipe?: number;
  showThought?: boolean;
  isEditing?: boolean;
  editText?: string;
  copied?: boolean;
  isError?: boolean;
  errorDetails?: ErrorDetails;
  errorCopied?: boolean;
}

export interface GarmentSlot {
  slot_id: string;
  canonical_name: string;
  noun_anchors: string[];
  body_zone: string;
  sensory_clause?: string;
  status: 'Worn' | 'Displaced' | 'Damaged' | 'Removed';
  last_mutated_turn: number;
}

export interface CoreMemory {
  current_mood: string;
  current_scene_location: string;
  hidden_character_goal: string;
  character_attire?: string;
  user_attire?: string;
  garment_slots?: GarmentSlot[];
  user_garment_slots?: GarmentSlot[];
  trust_score: number;
  intimacy_stage: string;
  known_user_secrets: string[];
  active_promises: string[];
}

export interface RunnerStatus {
  base_url: string;
  model_name: string;
  api_token?: string;
  available_models: string[];
  is_online?: boolean;
  connection_error?: string;
}

export interface CharacterSummary {
  id: string;
  name: string;
  description: string;
  avatar_url?: string;
  first_mes: string;
  tags: string[];
  appearance?: string;
  clothing?: string;
  created_at: number;
  creator?: string;
  description_html?: string;
  alternate_greetings_count?: number;
}

export interface CharacterCard {
  name: string;
  description: string;
  personality: string;
  scenario: string;
  first_mes: string;
  appearance?: string;
  clothing?: string;
  appearance_prose?: string;
  wardrobe_prose?: string;
  default_attire?: string[];
  signature_features?: string[];
  visual_source?: string;
  alternate_greetings?: string[];
  mes_example?: string;
  creator_notes?: string;
  tags?: string[];
  avatar_url?: string;
  avatar?: string;
  extensions?: {
    avatar?: string;
    local_avatar?: string;
    card_id?: string;
    chat_id?: string;
    creator?: string;
    description_html?: string;
    user_persona?: { name?: string; appearance?: string };
    imported_messages?: any[];
    [key: string]: any;
  };
}

export interface ChatSessionSummary {
  id: string;
  character_id: string;
  title: string;
  user_name: string;
  persona_id?: string;
  message_count: number;
  last_message_preview: string;
  created_at: number;
  updated_at: number;
}

export interface UserPersona {
  id: string;
  name: string;
  avatar_path?: string | null;
  gender_identity: string;
  pronouns: string;
  age: string;
  physical_appearance: string;
  default_clothing: string[];
  personality_traits: string[];
  backstory: string;
  speech_style: string;
  is_default: boolean;
  created_at: number;
  updated_at: number;
}

export interface LoadedMessage {
  id: string;
  role: 'user' | 'assistant';
  thought?: string;
  dialogue: string;
  turn_index: number;
  swipe_index: number;
  swipes: string[];
  swipe_thoughts: string[];
  current_swipe: number;
  created_at: number;
}

export interface SystemLog {
  id: string;
  time: string;
  level: 'info' | 'warn' | 'error';
  category: string;
  message: string;
  rawDetails?: string;
}

export interface Lorebook {
  id: string;
  name: string;
  description: string;
  entry_count: number;
  created_at: number;
  updated_at: number;
}

export interface LorebookEntry {
  id: string;
  lorebook_id: string;
  name: string;
  enabled: boolean;
  constant: boolean;
  keys: string[];
  secondary_keys: string[];
  selective_logic: 'and_any' | 'and_all' | 'not_any' | 'not_all';
  regex_pattern?: string;
  case_sensitive: boolean;
  match_whole_words: boolean;
  exclude_recursion: boolean;
  prevent_further_recursion: boolean;
  scan_depth_override?: number;
  priority: number;
  insertion_order: number;
  position: string;
  content: string;
}

export interface ActivatedLore {
  entry: LorebookEntry;
  token_cost: number;
}

export interface TokenBudgetUsage {
  system_tokens: number;
  persona_tokens: number;
  human_tokens: number;
  archival_tokens: number;
  dialogue_tokens: number;
  generated_tokens: number;
}

export interface ThemeDefinition {
  id: string;
  name: string;
  category: string;
  desc: string;
  previewColors: string[];
  bgMain: string;
  bgSidebar: string;
  bgCard: string;
  bgInput: string;
  borderColor: string;
  borderLight: string;
  accentColor: string;
  accentHover: string;
  accentRgb: string;
  textMain: string;
  textMuted: string;
  userBubbleBg: string;
  userBubbleBorder: string;
  botBubbleBg: string;
  botBubbleBorder: string;
}

export type AppView = 'home' | 'character-page' | 'chat';
export type HomeDensity = 'comfortable' | 'compact' | 'list';

export interface CommandAction {
  id: string;
  category: 'Navigation' | 'Character' | 'Settings' | 'World Info';
  title: string;
  subtitle?: string;
  badge?: string;
  action: () => void;
}
