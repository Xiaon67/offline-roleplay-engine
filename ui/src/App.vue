<script setup lang="ts">
import { ref, computed, onMounted, onUnmounted, nextTick, watch } from 'vue';
import { Channel } from '@tauri-apps/api/core';
import {
  Brain,
  Send,
  Shield,
  Upload,
  Sliders,
  Terminal,
  Plus,
  User,
  Users,
  Search,
  Sparkles,
  FastForward,
  History,
  MessageSquare,
  Zap,
  GitBranch,
  ArrowDown,
  Square,
  Compass,
  BookOpen,
  BookMarked,
  Command,
  Glasses,
  PanelLeftClose,
  PanelLeft,
  ChevronDown,
  RotateCcw,
  FileText,
  Download,
  Pencil,
  WifiOff,
  RefreshCw,
} from 'lucide-vue-next';

import type {
  ActivatedLore,
  AppView,
  CharacterCard,
  CharacterSummary,
  ChatSessionSummary,
  CommandAction,
  CoreMemory,
  HomeDensity,
  LoadedMessage,
  Lorebook,
  LorebookEntry,
  Message,
  RunnerStatus,
  SystemLog,
  TokenBudgetUsage,
  UserPersona,
} from './types/roleplay';
import type { CharacterVisualModel } from './components/character/VisualScannerPanel.vue';
import { useThemeSettings } from './composables/useThemeSettings';
import { safeInvoke, isTauriRuntime } from './utils/tauriBridge';
import { buildErrorDetails, formatErrorReport } from './utils/errorDiagnostics';
import { extractCardJsonFromPngFile } from './utils/pngCardParser';

import ExploreHomeView from './components/home/ExploreHomeView.vue';
import CharacterProfileView from './components/character/CharacterProfileView.vue';
import ChatMessageItem from './components/chat/ChatMessageItem.vue';
import ProseRenderer from './components/chat/ProseRenderer.vue';
import TacticalInspectorDrawer from './components/chat/TacticalInspectorDrawer.vue';
import SettingsModal from './components/modals/SettingsModal.vue';
import PersonaManagerModal from './components/modals/PersonaManagerModal.vue';
import LorebookManagerModal from './components/modals/LorebookManagerModal.vue';
import ImportModal from './components/modals/ImportModal.vue';
import CharacterSheetModal from './components/modals/CharacterSheetModal.vue';
import CharacterLibraryModal from './components/modals/CharacterLibraryModal.vue';
import SessionsDrawerModal from './components/modals/SessionsDrawerModal.vue';
import LogsModal from './components/modals/LogsModal.vue';
import CommandPalette from './components/modals/CommandPalette.vue';
import ConfirmModal from './components/modals/ConfirmModal.vue';
import LettaQuickEditModal from './components/modals/LettaQuickEditModal.vue';

const defaultCharacterCard: CharacterCard = {
  name: 'New Companion',
  description: '',
  personality: '',
  scenario: '',
  appearance: '',
  clothing: '',
  appearance_prose: '',
  wardrobe_prose: '',
  default_attire: [],
  signature_features: [],
  visual_source: 'raw_card',
  first_mes: '',
  alternate_greetings: [],
  avatar: '',
};

// Active Character & Letta Core Memory
const activeCharacter = ref<CharacterCard>({ ...defaultCharacterCard });
const activeCharacterId = ref('');
const coreMemory = ref<CoreMemory>({
  current_mood: 'Neutral',
  current_scene_location: 'Starting Scene',
  hidden_character_goal: '',
  trust_score: 0.0,
  intimacy_stage: 'Stranger',
  known_user_secrets: [],
  active_promises: [],
});

// Runner / Model Status
const runnerStatus = ref<RunnerStatus>({
  base_url: 'http://127.0.0.1:1234/v1',
  model_name: 'local-model',
  available_models: [],
  is_online: false,
});
const isScanningModels = ref(false);
const offlineBannerDismissed = ref(false);

const runnerIsOnline = computed(() => {
  if (runnerStatus.value.is_online !== undefined) return runnerStatus.value.is_online;
  return (runnerStatus.value.available_models?.length || 0) > 0;
});

// Settings & Theme Composable
const themeSettings = useThemeSettings(() => {
  updateRunnerConfig();
});
const {
  customModelInput,
  temperature,
  maxTokens,
  contextLimit,
  topP,
  repetitionPenalty,
  apiToken,
  isStreamingEnabled,
  autoScroll,
  userProfile,
  customSystemPrompt,
  postHistoryInstructions,
  fontSizePx,
  activeTheme,
  fontFamily,
  lineSpacing,
  paragraphSpacing,
  actionStyle,
  dialogueStyle,
  currentTheme,
  themeStyles,
  lineHeightMultiplier,
  paragraphSpacingClass,
  activeFontFamilyStack,
  resolvedDialogueColor,
  resolvedActionColor,
  applyGenerationPreset,
  resetSettingsToDefaults,
} = themeSettings;

// View & Routing State
const currentView = ref<AppView>('home');
const homeSearchQuery = ref('');
const homeDensity = ref<HomeDensity>((localStorage.getItem('ore_home_density') as HomeDensity) || 'comfortable');
watch(homeDensity, (val) => localStorage.setItem('ore_home_density', val));

const tagFilterState = ref<Record<string, 'include' | 'exclude'>>({});
const activeTagFilterCount = computed(() => Object.keys(tagFilterState.value).length);

function toggleTagFilter(tag: string) {
  if (tag === 'All') {
    tagFilterState.value = {};
    return;
  }
  const cur = tagFilterState.value[tag];
  if (!cur) tagFilterState.value[tag] = 'include';
  else if (cur === 'include') tagFilterState.value[tag] = 'exclude';
  else delete tagFilterState.value[tag];
}

function clearTagFilters() {
  tagFilterState.value = {};
}

// Library & Character Page State
const savedCharacters = ref<CharacterSummary[]>([]);
const isLoadingCharacters = ref(false);
const viewingCard = ref<CharacterCard | null>(null);
const viewingCardId = ref('');
const viewingCardSwipes = ref<string[]>([]);
const viewingCardSessions = ref<ChatSessionSummary[]>([]);

const homeTags = computed(() => {
  const set = new Set<string>();
  for (const c of savedCharacters.value) {
    if (c.tags) {
      for (const t of c.tags) {
        if (t && t.trim()) set.add(t.trim());
      }
    }
  }
  return ['All', ...Array.from(set).slice(0, 16)];
});

const filteredHomeCharacters = computed(() => {
  const includes = Object.entries(tagFilterState.value)
    .filter(([, s]) => s === 'include')
    .map(([tag]) => tag.toLowerCase());
  const excludes = Object.entries(tagFilterState.value)
    .filter(([, s]) => s === 'exclude')
    .map(([tag]) => tag.toLowerCase());
  const q = homeSearchQuery.value.trim().toLowerCase();

  return savedCharacters.value.filter((c) => {
    const charTags = (c.tags || []).map((t) => t.toLowerCase());
    const matchesSearch =
      !q ||
      c.name.toLowerCase().includes(q) ||
      c.description.toLowerCase().includes(q) ||
      (c.creator && c.creator.toLowerCase().includes(q)) ||
      charTags.some((t) => t.includes(q));

    const matchesIncludes = includes.length === 0 || includes.every((inc) => charTags.includes(inc));
    const matchesExcludes = excludes.length === 0 || !excludes.some((exc) => charTags.includes(exc));
    return matchesSearch && matchesIncludes && matchesExcludes;
  });
});

const activeCharacterAsSummary = computed<CharacterSummary>(() => {
  const found = savedCharacters.value.find((c) => c.id === activeCharacterId.value);
  if (found) return found;
  return {
    id: activeCharacterId.value,
    name: activeCharacter.value.name,
    description: activeCharacter.value.description,
    avatar_url: activeCharacter.value.avatar,
    first_mes: activeCharacter.value.first_mes,
    tags: [],
    created_at: Date.now(),
  };
});

function getCardAvatar(card: any): string {
  if (!card) return '';
  if (viewingCardId.value && card === viewingCard.value) {
    const found = savedCharacters.value.find((c) => c.id === viewingCardId.value);
    if (found?.avatar_url && found.avatar_url.startsWith('data:')) return found.avatar_url;
  }
  if (card.id) {
    const found = savedCharacters.value.find((c) => c.id === card.id);
    if (found?.avatar_url && found.avatar_url.startsWith('data:')) return found.avatar_url;
  }
  if (card.avatar && typeof card.avatar === 'string' && card.avatar.trim()) return card.avatar;
  if (card.avatar_url && typeof card.avatar_url === 'string' && card.avatar_url.trim()) return card.avatar_url;
  if (card.id) {
    const found = savedCharacters.value.find((c) => c.id === card.id);
    if (found?.avatar_url) return found.avatar_url;
  }
  if (card.extensions?.avatar && typeof card.extensions.avatar === 'string' && card.extensions.avatar.trim()) {
    return card.extensions.avatar;
  }
  if (card.extensions?.local_avatar && typeof card.extensions.local_avatar === 'string' && card.extensions.local_avatar.trim()) {
    return card.extensions.local_avatar;
  }
  return '';
}

// Chat & Streaming State
const activeSessionId = ref<string>(crypto.randomUUID());
const characterSessions = ref<ChatSessionSummary[]>([]);
const userInput = ref('');
const composerTextareaRef = ref<HTMLTextAreaElement | null>(null);
const chatScrollContainer = ref<HTMLElement | null>(null);
const userScrolledUp = ref(false);
const isStreaming = ref(false);
const isContinuing = ref(false);
const streamThought = ref('');
const streamDialogue = ref('');
const streamThoughtDurationMs = ref<number | undefined>(undefined);
const streamStartTime = ref<number>(0);
const lastTurnMessageId = ref<string | null>(null);
const lastTokenUsage = ref<TokenBudgetUsage | null>(null);

const liveTokensPerSec = computed(() => {
  if (!isStreaming.value || !streamStartTime.value) return 0;
  const elapsedSec = Math.max(0.25, (Date.now() - streamStartTime.value) / 1000);
  const estTokens = (streamDialogue.value.length + streamThought.value.length) / 3.8;
  return estTokens / elapsedSec;
});

const messages = ref<Message[]>([]);

const lastMessageIsAssistant = computed(() => {
  if (messages.value.length === 0) return false;
  const last = messages.value[messages.value.length - 1];
  return Boolean(last && last.role === 'assistant' && !last.isError);
});

const latestAssistantIndex = computed(() => {
  for (let i = messages.value.length - 1; i >= 0; i--) {
    if (messages.value[i].role === 'assistant' && !messages.value[i].isError) return i;
  }
  return -1;
});

// UI Drawers & Modals
const showSettingsModal = ref(false);
const settingsInitialTab = ref<'generation' | 'prompt' | 'persona' | 'display'>('generation');
const showImportModal = ref(false);
const showLogsModal = ref(false);
const showCharacterLibrary = ref(false);
const showSessionsDrawer = ref(false);
const showCharacterSheetModal = ref(false);
const showPersonaModal = ref(false);
const showChatSidebar = ref(false);
const showActionsMenu = ref(false);
const showInspectorDrawer = ref(false);
const showLettaQuickEdit = ref(false);
const showCommandPalette = ref(false);
const commandQuery = ref('');
const showLorebookModal = ref(false);
const isZenMode = ref(false);

// Multi-Persona State
const userPersonas = ref<UserPersona[]>([]);
const activePersona = ref<UserPersona | null>(null);
const bindToActiveChar = ref(false);
const editingPersona = ref<UserPersona>({
  id: '',
  name: 'User',
  avatar_path: null,
  gender_identity: 'Non-binary',
  pronouns: 'they/them',
  age: '24',
  physical_appearance: '',
  default_clothing: ['Casual shirt', 'Dark denim', 'Sneakers'],
  personality_traits: ['Observant', 'Supportive', 'Adaptable'],
  backstory: '',
  speech_style: 'Conversational, descriptive',
  is_default: false,
  created_at: 0,
  updated_at: 0,
});

// Character Sheet & Visual Model State
const isSavingCharacterSheet = ref(false);
const editingCharacterSheet = ref({
  id: '',
  name: '',
  avatar: '',
  appearance: '',
  clothing: '',
  personality: '',
  scenario: '',
  description: '',
  first_mes: '',
});

const currentVisualModel = ref<CharacterVisualModel>({
  characterId: '',
  characterName: '',
  avatarUrl: '',
  appearanceProse: '',
  wardrobeProse: '',
  itemizedAttire: [],
  signatureFeatures: [],
  visualSource: 'raw_card',
});

// Importer State
const cardUrlInput = ref('');
const jsonInputText = ref('');
const isImporting = ref(false);
const importError = ref('');
const clipboardAutoImporting = ref(false);

// Lorebooks State
const allLorebooks = ref<Lorebook[]>([]);
const selectedLorebook = ref<Lorebook | null>(null);
const lorebookEntries = ref<LorebookEntry[]>([]);
const editingEntry = ref<LorebookEntry | null>(null);
const isEditingNewEntry = ref(false);
const attachedCharacterLorebooks = ref<Lorebook[]>([]);
const lorebookTestText = ref('');
const simulatedActivatedLore = ref<ActivatedLore[]>([]);
const isTestingLorebook = ref(false);
const activeLoreHits = ref<ActivatedLore[]>([]);

// Confirm / Prompt Modal State
const confirmModal = ref({
  show: false,
  title: '',
  message: '',
  confirmText: 'Delete',
  confirmClass: 'bg-red-600 hover:bg-red-700',
  mode: 'confirm' as 'confirm' | 'prompt',
  initialValue: '',
  placeholder: '',
  onConfirm: (_val?: string) => {},
});

function askConfirm(
  title: string,
  message: string,
  onConfirm: () => void,
  confirmText = 'Delete',
  confirmClass = 'bg-red-600 hover:bg-red-700'
) {
  confirmModal.value = {
    show: true,
    title,
    message,
    confirmText,
    confirmClass,
    mode: 'confirm',
    initialValue: '',
    placeholder: '',
    onConfirm: () => onConfirm(),
  };
}

function askPrompt(
  title: string,
  message: string,
  initialValue: string,
  onConfirm: (val?: string) => void,
  confirmText = 'Save'
) {
  confirmModal.value = {
    show: true,
    title,
    message,
    confirmText,
    confirmClass: 'bg-pink-600 hover:bg-pink-500',
    mode: 'prompt',
    initialValue,
    placeholder: 'Enter title...',
    onConfirm,
  };
}

function executeConfirm(val?: string) {
  const cb = confirmModal.value.onConfirm;
  confirmModal.value.show = false;
  cb?.(val);
}

// Logs
const systemLogs = ref<SystemLog[]>([
  {
    id: 'log-1',
    time: new Date().toLocaleTimeString(),
    level: 'info',
    category: 'System',
    message: 'Offline Roleplay Engine client initialized.',
  },
]);

function addLog(level: 'info' | 'warn' | 'error', category: string, message: string, rawDetails?: string) {
  systemLogs.value.unshift({
    id: `${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
    time: new Date().toLocaleTimeString(),
    level,
    category,
    message,
    rawDetails,
  });
  if (systemLogs.value.length > 250) {
    systemLogs.value.length = 250;
  }
}

// Trust Tier
const trustTier = computed(() => {
  const s = coreMemory.value.trust_score ?? 0;
  if (s < -40) return { label: 'Hostile', color: 'text-red-400', bg: 'bg-red-500/20', border: 'border-red-500/30', badge: 'Hostile' };
  if (s < -10) return { label: 'Skeptical', color: 'text-orange-400', bg: 'bg-orange-500/20', border: 'border-orange-500/30', badge: 'Wary' };
  if (s < 25) return { label: 'Neutral', color: 'text-gray-300', bg: 'bg-gray-500/20', border: 'border-gray-500/30', badge: 'Neutral' };
  if (s < 60) return { label: 'Receptive', color: 'text-emerald-400', bg: 'bg-emerald-500/20', border: 'border-emerald-500/30', badge: 'Receptive' };
  if (s < 85) return { label: 'Confidant', color: 'text-cyan-400', bg: 'bg-cyan-500/20', border: 'border-cyan-500/30', badge: 'Confidant' };
  return { label: 'Devoted', color: 'text-purple-400', bg: 'bg-purple-500/20', border: 'border-purple-500/30', badge: 'Devoted' };
});

// Smart Auto-Scroll (Respects manual scroll-up, rAF-throttled during streaming)
let scrollRafId: number | null = null;

function onChatScroll() {
  const el = chatScrollContainer.value;
  if (!el) return;
  const dist = el.scrollHeight - el.scrollTop - el.clientHeight;
  userScrolledUp.value = dist > 64;
}

function scrollToBottom(force = false) {
  if (!force && (!autoScroll.value || userScrolledUp.value)) return;
  if (scrollRafId !== null) return;
  scrollRafId = requestAnimationFrame(() => {
    scrollRafId = null;
    nextTick(() => {
      const el = chatScrollContainer.value;
      if (!el) return;
      if (force || (autoScroll.value && !userScrolledUp.value)) {
        el.scrollTop = el.scrollHeight;
        if (force) userScrolledUp.value = false;
      }
    });
  });
}

function resizeComposer() {
  const el = composerTextareaRef.value;
  if (!el) return;
  el.style.height = 'auto';
  el.style.height = `${Math.min(160, Math.max(36, el.scrollHeight))}px`;
}

// Progress Channel (Handles ThoughtDelta, ThoughtComplete, DialogueDelta, TurnComplete, StreamError)
function setupProgressChannel() {
  if (!isTauriRuntime()) {
    return { onmessage: () => {} } as any;
  }
  const channel = new Channel<any>();
  channel.onmessage = (event: any) => {
    const data = typeof event === 'string' ? JSON.parse(event) : event;
    if (!data) return;

    const eventType = data.event || data.type;
    const payload = data.data ?? data;

    if (eventType === 'ThoughtDelta') {
      const text = payload?.text ?? (typeof payload === 'string' ? payload : '');
      streamThought.value = (streamThought.value + text).replace(/@ATTIRE:[^\n\r]*/gi, '');
      if (isStreamingEnabled.value) scrollToBottom();
    } else if (eventType === 'ThoughtComplete') {
      if (typeof payload?.duration_ms === 'number') {
        streamThoughtDurationMs.value = payload.duration_ms;
      }
      if (payload?.extracted_mood && typeof payload.extracted_mood === 'string') {
        coreMemory.value.current_mood = payload.extracted_mood;
      }
    } else if (eventType === 'DialogueDelta') {
      const text = payload?.text ?? (typeof payload === 'string' ? payload : '');
      streamDialogue.value = (streamDialogue.value + text).replace(/@ATTIRE:[^\n\r]*/gi, '');
      if (isStreamingEnabled.value) scrollToBottom();
    } else if (eventType === 'TurnComplete') {
      if (payload?.message_id) {
        lastTurnMessageId.value = String(payload.message_id);
      }
      if (payload?.token_usage) {
        lastTokenUsage.value = payload.token_usage;
      }
    } else if (eventType === 'StreamError') {
      const reason = payload?.reason || 'Streaming interrupted';
      addLog('error', 'Inference', reason);
    }
  };
  return channel;
}

// Hover Preview Popover
const hoveredCard = ref<CharacterSummary | null>(null);
let hoverTimer: ReturnType<typeof setTimeout> | null = null;
const hoverPos = ref({ x: 0, y: 0 });

function onCardMouseEnter(bot: CharacterSummary, event: MouseEvent) {
  if (hoverTimer) clearTimeout(hoverTimer);
  const target = event.currentTarget as HTMLElement;
  const rect = target.getBoundingClientRect();
  hoverTimer = setTimeout(() => {
    hoveredCard.value = bot;
    const w = 360;
    const h = 380;
    let x = rect.right + 12;
    if (x + w > window.innerWidth) x = Math.max(12, rect.left - w - 12);
    let y = rect.top;
    if (y + h > window.innerHeight) y = Math.max(12, window.innerHeight - h - 16);
    hoverPos.value = { x, y };
  }, 280);
}

function onCardMouseLeave() {
  if (hoverTimer) clearTimeout(hoverTimer);
  hoverTimer = setTimeout(() => {
    hoveredCard.value = null;
  }, 160);
}

// Command Palette
const commandPaletteItems = computed<CommandAction[]>(() => {
  const items: CommandAction[] = [
    {
      id: 'cmd-explore',
      category: 'Navigation',
      title: 'Explore Characters',
      subtitle: 'View the character roster home screen',
      badge: 'Home',
      action: () => {
        currentView.value = 'home';
        showCommandPalette.value = false;
      },
    },
    {
      id: 'cmd-lorebooks',
      category: 'World Info',
      title: 'World Info & Lorebooks',
      subtitle: 'Manage keyword triggers and SillyTavern imports',
      badge: 'Lore',
      action: () => {
        openLorebookManagerModal();
        showCommandPalette.value = false;
      },
    },
    {
      id: 'cmd-import',
      category: 'Navigation',
      title: 'Import Character Card',
      subtitle: 'Upload TavernCard V2 PNG/JSON, fetch direct card URL, or paste JSON',
      badge: 'Import',
      action: () => {
        showImportModal.value = true;
        showCommandPalette.value = false;
      },
    },
    {
      id: 'cmd-zen',
      category: 'Settings',
      title: 'Toggle Zen / Novel Reading Mode',
      subtitle: 'Distraction-free roleplay reader (Ctrl+J)',
      badge: 'Zen',
      action: () => {
        if (currentView.value !== 'chat') currentView.value = 'chat';
        isZenMode.value = !isZenMode.value;
        showCommandPalette.value = false;
      },
    },
    {
      id: 'cmd-density-comf',
      category: 'Settings',
      title: 'Comfortable Grid Layout',
      subtitle: 'Spacious 3:4 character cards with descriptions',
      badge: 'View',
      action: () => {
        homeDensity.value = 'comfortable';
        currentView.value = 'home';
        showCommandPalette.value = false;
      },
    },
    {
      id: 'cmd-density-comp',
      category: 'Settings',
      title: 'Compact Poster Grid Layout',
      subtitle: 'Dense visual grid displaying more characters',
      badge: 'View',
      action: () => {
        homeDensity.value = 'compact';
        currentView.value = 'home';
        showCommandPalette.value = false;
      },
    },
    {
      id: 'cmd-density-list',
      category: 'Settings',
      title: 'Tactical List Layout',
      subtitle: 'Clean table row view with direct chat CTAs',
      badge: 'View',
      action: () => {
        homeDensity.value = 'list';
        currentView.value = 'home';
        showCommandPalette.value = false;
      },
    },
    {
      id: 'cmd-settings',
      category: 'Settings',
      title: 'Open Settings & Diagnostics',
      subtitle: 'Model parameters, themes, and prompt directives',
      badge: 'Config',
      action: () => {
        openSettings('generation');
        showCommandPalette.value = false;
      },
    },
  ];

  for (const bot of savedCharacters.value) {
    items.push({
      id: `bot-${bot.id}`,
      category: 'Character',
      title: bot.name,
      subtitle: bot.creator ? `@${bot.creator} • ${bot.description.slice(0, 65)}` : bot.description.slice(0, 75),
      badge: bot.tags && bot.tags.length > 0 ? `#${bot.tags[0]}` : 'Bot',
      action: () => {
        quickStartChat(bot);
        showCommandPalette.value = false;
      },
    });
  }

  const q = commandQuery.value.trim().toLowerCase();
  if (!q) return items.slice(0, 16);
  return items
    .filter((it) => it.title.toLowerCase().includes(q) || (it.subtitle && it.subtitle.toLowerCase().includes(q)))
    .slice(0, 16);
});

// Helper: Resolve initial greeting
function resolveInitialGreeting(card: CharacterCard): string {
  const raw = (card.first_mes || '').trim();
  const clean = raw.replace(/[.!?,*\s]/g, '');
  if (clean.length < 3) {
    if (card.description) {
      const firstLine = card.description.split('\n')[0].trim();
      return `*${firstLine}* "Greetings. State your purpose."`;
    }
    return '*Appears before you, observing with a cold, guarded expression.*';
  }
  return raw;
}

// Personas
function getEffectiveUserDescription(): string {
  if (activePersona.value) {
    const p = activePersona.value;
    const parts: string[] = [];
    if (p.physical_appearance) parts.push(`Appearance: ${p.physical_appearance}`);
    if (p.gender_identity || p.pronouns || p.age) {
      const bio: string[] = [];
      if (p.gender_identity) bio.push(`Gender: ${p.gender_identity}`);
      if (p.pronouns) bio.push(`Pronouns: ${p.pronouns}`);
      if (p.age) bio.push(`Age: ${p.age}`);
      parts.push(bio.join(' | '));
    }
    if (p.default_clothing?.length) parts.push(`Current Clothing: ${p.default_clothing.join(', ')}`);
    if (p.personality_traits?.length) parts.push(`Personality: ${p.personality_traits.join(', ')}`);
    if (p.speech_style) parts.push(`Speech Style: ${p.speech_style}`);
    if (p.backstory) parts.push(`Backstory: ${p.backstory}`);
    return parts.join('\n');
  }
  return userProfile.value.description || '';
}

async function fetchUserPersonas() {
  try {
    const list = await safeInvoke<UserPersona[]>('get_user_personas');
    userPersonas.value = list;
    if (!activePersona.value && list.length > 0) {
      activePersona.value = list.find((p) => p.is_default) || list[0];
    }
  } catch (e) {
    console.error('Failed to fetch personas:', e);
  }
}

async function resolveActivePersonaForCurrentContext() {
  try {
    const p = await safeInvoke<UserPersona | null>('resolve_active_persona', {
      characterId: activeCharacterId.value || null,
      sessionId: activeSessionId.value || null,
    });
    if (p) {
      activePersona.value = p;
      userProfile.value.name = p.name;
      if (p.avatar_path) userProfile.value.avatar = p.avatar_path;
      userProfile.value.description = getEffectiveUserDescription();
    }
  } catch (e) {
    console.error('Failed to resolve active persona:', e);
  }
}

function openCreatePersonaModal() {
  editingPersona.value = {
    id: '',
    name: '',
    avatar_path: null,
    gender_identity: '',
    pronouns: '',
    age: '',
    physical_appearance: '',
    default_clothing: ['Casual outfit'],
    personality_traits: ['Observant'],
    backstory: '',
    speech_style: 'Descriptive, immersive',
    is_default: userPersonas.value.length === 0,
    created_at: 0,
    updated_at: 0,
  };
  bindToActiveChar.value = false;
  showPersonaModal.value = true;
}

function openEditPersonaModal(persona: UserPersona) {
  editingPersona.value = JSON.parse(JSON.stringify(persona));
  bindToActiveChar.value = false;
  showPersonaModal.value = true;
}

async function savePersona() {
  if (!editingPersona.value.name.trim()) return;
  try {
    const saved = await safeInvoke<UserPersona>('save_user_persona', { persona: editingPersona.value });
    if (bindToActiveChar.value && activeCharacterId.value) {
      await safeInvoke('bind_persona_to_character', {
        characterId: activeCharacterId.value,
        personaId: saved.id,
      });
    }
    await fetchUserPersonas();
    if (saved) activePersona.value = saved;
    showPersonaModal.value = false;
    addLog('info', 'Persona', `Saved user persona: ${editingPersona.value.name}`);
  } catch (e: any) {
    addLog('error', 'Persona', `Failed to save persona: ${e}`);
  }
}

function deletePersona(id: string) {
  askConfirm('Delete Persona', 'Are you sure you want to delete this user persona?', async () => {
    try {
      await safeInvoke('delete_user_persona', { id });
      await fetchUserPersonas();
      if (activePersona.value?.id === id) {
        activePersona.value = userPersonas.value[0] || null;
      }
      addLog('info', 'Persona', 'Persona deleted');
    } catch (e: any) {
      addLog('error', 'Persona', `Failed to delete persona: ${e}`);
    }
  });
}

async function selectPersona(persona: UserPersona) {
  activePersona.value = persona;
  userProfile.value.name = persona.name;
  if (persona.avatar_path) userProfile.value.avatar = persona.avatar_path;
  userProfile.value.description = getEffectiveUserDescription();
  if (persona.default_clothing?.length) {
    coreMemory.value.user_attire = persona.default_clothing.join(', ');
  }
  if (activeSessionId.value) {
    try {
      await safeInvoke('set_session_persona', { sessionId: activeSessionId.value, personaId: persona.id });
    } catch {}
    const sess = characterSessions.value.find((s) => s.id === activeSessionId.value);
    if (sess) {
      sess.persona_id = persona.id;
      sess.user_name = persona.name;
    }
  }
  addLog('info', 'Persona', `Switched active persona to "${persona.name}".`);
}

// Character Loading & Management
async function loadVisualModelForCharacter(charId: string, charName: string, avatarUrl: string) {
  if (!charId) return;
  try {
    const res = await safeInvoke<{
      appearanceProse: string;
      wardrobeProse: string;
      itemizedAttire: string[];
      signatureFeatures: string[];
      visualSource: string;
    }>('get_character_visual_model', { characterId: charId });

    currentVisualModel.value = {
      characterId: charId,
      characterName: charName,
      avatarUrl,
      appearanceProse: res.appearanceProse || '',
      wardrobeProse: res.wardrobeProse || '',
      itemizedAttire: res.itemizedAttire || [],
      signatureFeatures: res.signatureFeatures || [],
      visualSource: res.visualSource || 'raw_card',
    };
  } catch {
    currentVisualModel.value = {
      characterId: charId,
      characterName: charName,
      avatarUrl,
      appearanceProse: editingCharacterSheet.value.appearance || '',
      wardrobeProse: editingCharacterSheet.value.clothing || '',
      itemizedAttire: [],
      signatureFeatures: [],
      visualSource: 'raw_card',
    };
  }
}

function onVisualModelSaved(updated: CharacterVisualModel) {
  currentVisualModel.value = updated;
  if (editingCharacterSheet.value.id === updated.characterId) {
    editingCharacterSheet.value.appearance = updated.appearanceProse;
    editingCharacterSheet.value.clothing = updated.wardrobeProse;
  }
  if (viewingCard.value && viewingCardId.value === updated.characterId) {
    viewingCard.value.appearance = updated.appearanceProse;
    viewingCard.value.clothing = updated.wardrobeProse;
    viewingCard.value.appearance_prose = updated.appearanceProse;
    viewingCard.value.wardrobe_prose = updated.wardrobeProse;
    viewingCard.value.default_attire = updated.itemizedAttire;
    viewingCard.value.signature_features = updated.signatureFeatures;
    viewingCard.value.visual_source = updated.visualSource;
  }
  if (activeCharacterId.value === updated.characterId) {
    activeCharacter.value.appearance = updated.appearanceProse;
    activeCharacter.value.clothing = updated.wardrobeProse;
    activeCharacter.value.appearance_prose = updated.appearanceProse;
    activeCharacter.value.wardrobe_prose = updated.wardrobeProse;
    activeCharacter.value.default_attire = updated.itemizedAttire;
    activeCharacter.value.signature_features = updated.signatureFeatures;
    activeCharacter.value.visual_source = updated.visualSource;
    coreMemory.value.character_attire = updated.wardrobeProse;
  }
  fetchSavedCharacters();
  addLog('info', 'Character', `Visual & Attire persisted for ${updated.characterName}.`);
}

function getEditingSheetAvatar(): string {
  const charId = editingCharacterSheet.value.id;
  if (charId) {
    const found = savedCharacters.value.find((c) => c.id === charId);
    if (found?.avatar_url?.trim()) return found.avatar_url;
  }
  if (viewingCard.value && viewingCardId.value === charId) {
    const av = getCardAvatar(viewingCard.value);
    if (av) return av;
  }
  if (activeCharacterId.value === charId) {
    const av = getCardAvatar(activeCharacter.value);
    if (av) return av;
  }
  return editingCharacterSheet.value.avatar?.trim() || '';
}

function openCharacterSheetModal(target?: boolean | any) {
  if (target && typeof target === 'object' && target.id) {
    const charSummary = savedCharacters.value.find((c) => c.id === target.id);
    editingCharacterSheet.value = {
      id: target.id,
      name: target.name || 'Character',
      avatar: charSummary?.avatar_url || target.avatar || target.avatar_url || '',
      appearance: target.appearance_prose || target.appearance || '',
      clothing: target.wardrobe_prose || target.clothing || '',
      personality: target.personality || '',
      scenario: target.scenario || '',
      description: target.description || '',
      first_mes: target.first_mes || '',
    };
  } else {
    const isFromViewing =
      target === true || (currentView.value === 'character-page' && viewingCard.value !== null && target !== false);
    const src = isFromViewing && viewingCard.value ? viewingCard.value : activeCharacter.value;
    const id = isFromViewing && viewingCard.value ? viewingCardId.value : activeCharacterId.value;
    const charSummary = savedCharacters.value.find((c) => c.id === id);
    editingCharacterSheet.value = {
      id,
      name: src.name,
      avatar: charSummary?.avatar_url || getCardAvatar(src),
      appearance: src.appearance_prose || src.appearance || '',
      clothing: src.wardrobe_prose || src.clothing || '',
      personality: src.personality || '',
      scenario: src.scenario || '',
      description: src.description || '',
      first_mes: src.first_mes || '',
    };
  }

  loadVisualModelForCharacter(
    editingCharacterSheet.value.id,
    editingCharacterSheet.value.name,
    getEditingSheetAvatar()
  );
  showCharacterSheetModal.value = true;
}

async function saveCharacterSheet() {
  isSavingCharacterSheet.value = true;
  try {
    if (activeCharacterId.value === editingCharacterSheet.value.id || !editingCharacterSheet.value.id) {
      activeCharacter.value.name = editingCharacterSheet.value.name;
      activeCharacter.value.appearance = editingCharacterSheet.value.appearance;
      activeCharacter.value.clothing = editingCharacterSheet.value.clothing;
      activeCharacter.value.personality = editingCharacterSheet.value.personality;
      activeCharacter.value.scenario = editingCharacterSheet.value.scenario;
      activeCharacter.value.description = editingCharacterSheet.value.description;
    }
    if (viewingCard.value && editingCharacterSheet.value.id === viewingCardId.value) {
      viewingCard.value.name = editingCharacterSheet.value.name;
      viewingCard.value.appearance = editingCharacterSheet.value.appearance;
      viewingCard.value.clothing = editingCharacterSheet.value.clothing;
      viewingCard.value.personality = editingCharacterSheet.value.personality;
      viewingCard.value.scenario = editingCharacterSheet.value.scenario;
      viewingCard.value.description = editingCharacterSheet.value.description;
    }
    if (editingCharacterSheet.value.id) {
      await safeInvoke('update_character_details', {
        id: editingCharacterSheet.value.id,
        name: editingCharacterSheet.value.name,
        description: editingCharacterSheet.value.description,
        personality: editingCharacterSheet.value.personality,
        scenario: editingCharacterSheet.value.scenario,
        appearance: editingCharacterSheet.value.appearance,
        clothing: editingCharacterSheet.value.clothing,
        firstMes: editingCharacterSheet.value.first_mes,
      });
      await fetchSavedCharacters();
      await fetchLorebooks();
    }
    showCharacterSheetModal.value = false;
    addLog('info', 'Character', `Saved character sheet for ${editingCharacterSheet.value.name}.`);
  } catch (err: any) {
    addLog('error', 'Character', `Failed to save character sheet: ${err}`);
  } finally {
    isSavingCharacterSheet.value = false;
  }
}

function deleteActiveCharacterFromSheet() {
  const charId = editingCharacterSheet.value.id || activeCharacterId.value;
  if (!charId) return;
  const charItem: CharacterSummary = savedCharacters.value.find((c) => c.id === charId) || {
    id: charId,
    name: editingCharacterSheet.value.name || activeCharacter.value.name,
    description: editingCharacterSheet.value.description,
    avatar_url: activeCharacter.value.avatar,
    first_mes: editingCharacterSheet.value.first_mes,
    tags: [],
    created_at: Date.now(),
  };
  showCharacterSheetModal.value = false;
  deleteSavedCharacter(charItem, new Event('click'));
}

async function openCharacterPage(charSummary: CharacterSummary) {
  viewingCardId.value = charSummary.id;
  try {
    const card = await safeInvoke<CharacterCard>('load_character_by_id', { id: charSummary.id });
    const resolvedAvatar =
      charSummary.avatar_url?.startsWith('data:')
        ? charSummary.avatar_url
        : card.avatar?.startsWith('data:')
          ? card.avatar
          : card.avatar_url?.startsWith('data:')
            ? card.avatar_url
            : card.avatar ||
              card.avatar_url ||
              charSummary.avatar_url ||
              card.extensions?.avatar ||
              card.extensions?.local_avatar ||
              '';
    card.avatar = resolvedAvatar;
    card.avatar_url = resolvedAvatar;
    if (card.appearance_prose && (!card.appearance || card.appearance.length < card.appearance_prose.length)) {
      card.appearance = card.appearance_prose;
    }
    if (card.wardrobe_prose && (!card.clothing || card.clothing.length < card.wardrobe_prose.length)) {
      card.clothing = card.wardrobe_prose;
    }
    viewingCard.value = card;
    const greeting = resolveInitialGreeting(card);
    viewingCardSwipes.value =
      card.alternate_greetings && card.alternate_greetings.length > 0
        ? [greeting, ...card.alternate_greetings.filter((g) => g !== greeting)]
        : [greeting];

    try {
      viewingCardSessions.value = await safeInvoke<ChatSessionSummary[]>('get_character_sessions', {
        characterId: charSummary.id,
      });
    } catch {
      viewingCardSessions.value = [];
    }

    await fetchCharacterLorebooks(charSummary.id);
    currentView.value = 'character-page';
    loadVisualModelForCharacter(charSummary.id, card.name, resolvedAvatar);
  } catch (e: any) {
    addLog('error', 'Character', `Failed to load character card: ${e}`);
  }
}

async function quickStartChat(charItem: CharacterSummary) {
  await selectSavedCharacter(charItem);
  currentView.value = 'chat';
}

function viewingCardToSummary(overrideGreeting?: string): CharacterSummary {
  const c = viewingCard.value!;
  return {
    id: viewingCardId.value,
    name: c.name,
    description: c.description,
    avatar_url: c.avatar || c.avatar_url,
    first_mes: overrideGreeting || c.first_mes,
    tags: c.tags || [],
    created_at: Date.now(),
  };
}

async function startChatFromPage() {
  if (!viewingCard.value) return;
  await selectSavedCharacter(viewingCardToSummary());
  currentView.value = 'chat';
}

async function startNewChatFromPage() {
  if (!viewingCard.value) return;
  await selectSavedCharacter(viewingCardToSummary());
  await startNewChat();
  currentView.value = 'chat';
}

async function startChatWithSelectedGreeting(swipeIdx: number) {
  if (!viewingCard.value) return;
  const chosenGreeting = viewingCardSwipes.value[swipeIdx] || viewingCard.value.first_mes;
  await selectSavedCharacter(viewingCardToSummary(chosenGreeting));
  activeCharacter.value.first_mes = chosenGreeting;
  await startNewChat();
  currentView.value = 'chat';
}

async function resumeSessionFromPage(session: ChatSessionSummary) {
  if (!viewingCard.value) return;
  await selectSavedCharacter(viewingCardToSummary());
  await switchChatSession(session);
  currentView.value = 'chat';
}

async function copyViewingCardJson() {
  if (!viewingCard.value) return;
  try {
    await navigator.clipboard.writeText(JSON.stringify(viewingCard.value, null, 2));
    addLog('info', 'Character', `Copied ${viewingCard.value.name} card JSON to clipboard`);
  } catch (e) {
    console.error('Failed to copy card JSON:', e);
  }
}

function deleteViewingCardFromPage() {
  if (!viewingCard.value || !viewingCardId.value) return;
  deleteSavedCharacter(viewingCardToSummary(), new Event('click'));
  currentView.value = 'home';
}

function applyLoadedCard(card: CharacterCard, id?: string) {
  if (id) activeCharacterId.value = id;
  else if (card.extensions?.card_id) activeCharacterId.value = card.extensions.card_id;

  const cleanName = card.name.includes(':') ? card.name.split(':')[0].trim() : card.name.trim();
  activeCharacter.value.name = cleanName;
  activeCharacter.value.description = card.description;
  activeCharacter.value.personality = card.personality;
  activeCharacter.value.scenario = card.scenario;
  activeCharacter.value.appearance = card.appearance_prose || card.appearance || '';
  activeCharacter.value.clothing = card.wardrobe_prose || card.clothing || '';
  activeCharacter.value.appearance_prose = card.appearance_prose || card.appearance || '';
  activeCharacter.value.wardrobe_prose = card.wardrobe_prose || card.clothing || '';
  activeCharacter.value.default_attire = card.default_attire || [];
  activeCharacter.value.signature_features = card.signature_features || [];
  activeCharacter.value.visual_source = card.visual_source || 'auto_import';
  coreMemory.value.character_attire = card.wardrobe_prose || card.clothing || '';

  const resolvedAvatar =
    card.avatar ||
    card.avatar_url ||
    card.extensions?.avatar ||
    card.extensions?.local_avatar ||
    (id && savedCharacters.value.find((c) => c.id === id)?.avatar_url) ||
    '';
  if (resolvedAvatar) activeCharacter.value.avatar = resolvedAvatar;

  currentVisualModel.value = {
    characterId: activeCharacterId.value,
    characterName: cleanName,
    avatarUrl: resolvedAvatar,
    appearanceProse: card.appearance_prose || card.appearance || '',
    wardrobeProse: card.wardrobe_prose || card.clothing || '',
    itemizedAttire: card.default_attire || [],
    signatureFeatures: card.signature_features || [],
    visualSource: card.visual_source || 'auto_import',
  };

  const greeting = resolveInitialGreeting(card);
  activeCharacter.value.first_mes = greeting;
  activeCharacter.value.alternate_greetings =
    card.alternate_greetings && card.alternate_greetings.length > 0
      ? [greeting, ...card.alternate_greetings.filter((g) => g !== greeting && g.length > 3)]
      : [greeting];

  if (card.extensions?.user_persona) {
    const p = card.extensions.user_persona;
    if (p.name && (!userProfile.value.name || userProfile.value.name === 'You')) userProfile.value.name = p.name;
    if (p.appearance && (!userProfile.value.description || userProfile.value.description.includes('wandering scholar'))) {
      userProfile.value.description = p.appearance;
    }
  }

  activeSessionId.value = crypto.randomUUID();
  const imported = card.extensions?.imported_messages;
  if (imported && Array.isArray(imported) && imported.length > 1) {
    messages.value = imported.map((m: any, idx: number) => ({
      id: m.id || `${Date.now()}_${idx}`,
      role: m.role || 'assistant',
      turnIndex: idx,
      thought: idx === 0 ? 'Character initialized from imported card.' : undefined,
      dialogue: m.dialogue || '',
      swipes: idx === 0 ? activeCharacter.value.alternate_greetings : [m.dialogue || ''],
      swipeThoughts: idx === 0 ? activeCharacter.value.alternate_greetings?.map(() => 'Greeting swipe') : [],
      currentSwipe: 0,
      showThought: false,
    }));
  } else {
    messages.value = [
      {
        id: Date.now().toString(),
        role: 'assistant',
        turnIndex: 0,
        thought: 'Character initialized and loaded.',
        dialogue: greeting,
        swipes: activeCharacter.value.alternate_greetings,
        swipeThoughts: ['Initial greeting'],
        currentSwipe: 0,
        showThought: false,
      },
    ];
  }
}

async function fetchSavedCharacters() {
  isLoadingCharacters.value = true;
  try {
    const list = await safeInvoke<CharacterSummary[]>('get_saved_characters');
    savedCharacters.value = list;
    addLog('info', 'Library', `Loaded ${list.length} saved characters from library.`);
  } catch (e: any) {
    addLog('error', 'Library', `Failed to load character library: ${String(e?.message || e)}`);
  } finally {
    isLoadingCharacters.value = false;
  }
}

async function selectSavedCharacter(charItem: CharacterSummary) {
  localStorage.setItem('ore_active_character_id', charItem.id);
  try {
    const card = await safeInvoke<CharacterCard>('load_character_by_id', { id: charItem.id });
    applyLoadedCard(card, charItem.id);
  } catch {
    activeCharacterId.value = charItem.id;
    activeCharacter.value.name = charItem.name;
    activeCharacter.value.description = charItem.description;
    activeCharacter.value.first_mes = charItem.first_mes;
    if (charItem.avatar_url) activeCharacter.value.avatar = charItem.avatar_url;
  }
  showCharacterLibrary.value = false;
  addLog('info', 'Character', `Switched active character to: ${charItem.name}`);
  await fetchCharacterLorebooks(charItem.id);
  await fetchCharacterSessions(charItem.id);
  if (characterSessions.value.length > 0) {
    await switchChatSession(characterSessions.value[0]);
  } else {
    await startNewChat();
  }
}

function deleteSavedCharacter(charItem: CharacterSummary, event: Event) {
  event.stopPropagation();
  askConfirm(
    'Delete Character',
    `Are you sure you want to permanently remove "${charItem.name}" and all its chat sessions from your offline library?`,
    async () => {
      const idx = savedCharacters.value.findIndex((c) => c.id === charItem.id);
      if (idx !== -1) savedCharacters.value.splice(idx, 1);
      try {
        await safeInvoke('delete_character', { id: charItem.id });
        addLog('info', 'Library', `Permanently removed character: ${charItem.name}`);
        if (activeCharacterId.value === charItem.id) {
          if (savedCharacters.value.length > 0) {
            await selectSavedCharacter(savedCharacters.value[0]);
          } else {
            activeCharacterId.value = '';
            activeCharacter.value = { ...defaultCharacterCard };
            messages.value = [];
          }
        }
      } catch (e: any) {
        addLog('error', 'Library', `Failed to delete character: ${String(e?.message || e)}`);
        await fetchSavedCharacters();
      }
    }
  );
}

// Chat Actions: Copy, Edit, Delete, Swipes, Regenerate, Continue, Send, Stop, Branch
async function copyToClipboard(text: string, msg: Message) {
  try {
    await navigator.clipboard.writeText(text);
    msg.copied = true;
    setTimeout(() => {
      msg.copied = false;
    }, 2000);
  } catch (err) {
    console.error('Clipboard copy failed:', err);
  }
}

function startEditing(msg: Message) {
  msg.isEditing = true;
  msg.editText = msg.dialogue;
}

async function saveEdit(msg: Message) {
  if (msg.editText !== undefined && msg.editText.trim()) {
    msg.dialogue = msg.editText.trim();
    if (msg.swipes && msg.currentSwipe !== undefined) {
      msg.swipes[msg.currentSwipe] = msg.dialogue;
    }
    try {
      await safeInvoke('edit_message', { messageId: msg.id, dialogue: msg.dialogue });
    } catch {}
  }
  msg.isEditing = false;
}

function cancelEdit(msg: Message) {
  msg.isEditing = false;
}

function deleteMessage(index: number) {
  askConfirm(
    'Delete Message',
    'Are you sure you want to delete this message from the conversation?',
    async () => {
      const msg = messages.value[index];
      messages.value.splice(index, 1);
      if (msg?.id) {
        try {
          await safeInvoke('delete_message', { messageId: msg.id });
        } catch {}
      }
      fetchCharacterSessions();
    }
  );
}

function prevSwipe(msg: Message) {
  if (!msg.swipes || msg.currentSwipe === undefined || msg.currentSwipe <= 0) return;
  msg.currentSwipe--;
  msg.dialogue = msg.swipes[msg.currentSwipe];
  if (msg.swipeThoughts && msg.swipeThoughts[msg.currentSwipe] !== undefined) {
    msg.thought = msg.swipeThoughts[msg.currentSwipe];
  }
}

function nextSwipe(msg: Message) {
  if (!msg.swipes || msg.currentSwipe === undefined || msg.currentSwipe >= msg.swipes.length - 1) return;
  msg.currentSwipe++;
  msg.dialogue = msg.swipes[msg.currentSwipe];
  if (msg.swipeThoughts && msg.swipeThoughts[msg.currentSwipe] !== undefined) {
    msg.thought = msg.swipeThoughts[msg.currentSwipe];
  }
}

async function copyDiagnosticReport(msg: Message) {
  if (!msg.errorDetails) return;
  const report = formatErrorReport(
    msg.errorDetails,
    activeCharacter.value.name,
    activePersona.value ? activePersona.value.name : userProfile.value.name
  );
  try {
    await navigator.clipboard.writeText(report);
    msg.errorCopied = true;
    setTimeout(() => {
      msg.errorCopied = false;
    }, 2500);
  } catch (e) {
    console.error('Clipboard copy failed:', e);
  }
}

function buildGenerationParams() {
  return {
    sessionId: activeSessionId.value,
    characterId: activeCharacterId.value,
    characterName: activeCharacter.value.name,
    characterDescription: activeCharacter.value.description,
    characterPersonality: activeCharacter.value.personality,
    characterScenario: activeCharacter.value.scenario,
    characterAppearance: activeCharacter.value.appearance || '',
    characterClothing: activeCharacter.value.clothing || '',
    userName: activePersona.value ? activePersona.value.name : userProfile.value.name,
    userDescription: getEffectiveUserDescription(),
    personaId: activePersona.value ? activePersona.value.id : null,
    persona: activePersona.value ? activePersona.value : null,
    temperature: temperature.value,
    maxTokens: Math.max(128, Math.round(Number(maxTokens.value) || 2048)),
    contextLimit: Math.max(1024, Math.round(Number(contextLimit.value) || 8192)),
    topP: topP.value,
    repetitionPenalty: repetitionPenalty.value,
    customSystemPrompt: customSystemPrompt.value,
    postHistoryInstructions: postHistoryInstructions.value,
  };
}

async function regenerateAssistantTurn(msgIndex: number) {
  if (isStreaming.value) return;
  const msg = messages.value[msgIndex];
  if (!msg || msg.role !== 'assistant') return;

  const historyPayload = messages.value.slice(0, msgIndex).map((m, i) => ({
    role: m.role,
    thought: m.thought,
    dialogue: m.dialogue,
    turn_index: m.turnIndex ?? i,
  }));

  isStreaming.value = true;
  isContinuing.value = false;
  streamThought.value = '';
  streamDialogue.value = '';
  streamThoughtDurationMs.value = undefined;
  streamStartTime.value = Date.now();
  lastTurnMessageId.value = null;

  const streamChannel = setupProgressChannel();

  try {
    const reply = await safeInvoke<string>('generate_swipe_turn', {
      ...buildGenerationParams(),
      turnIndex: msg.turnIndex ?? msgIndex,
      history: historyPayload,
      onProgress: streamChannel,
    });

    if (!msg.swipes) {
      msg.swipes = [msg.dialogue];
      msg.swipeThoughts = [msg.thought || ''];
    }
    msg.swipes.push(reply);
    if (!msg.swipeThoughts) msg.swipeThoughts = [];
    msg.swipeThoughts.push(streamThought.value);
    msg.currentSwipe = msg.swipes.length - 1;
    msg.dialogue = reply;
    msg.thought = streamThought.value;
    msg.thoughtDurationMs = streamThoughtDurationMs.value;
    if (lastTurnMessageId.value) msg.id = lastTurnMessageId.value;
    msg.isError = false;
  } catch (e: any) {
    const rawErr = String(e?.message || e);
    addLog('error', 'Regenerate', rawErr);
    msg.isError = true;
    msg.errorDetails = buildErrorDetails(
      'Regenerate Turn (Swipe)',
      runnerStatus.value.base_url,
      runnerStatus.value.model_name,
      rawErr
    );
  } finally {
    isStreaming.value = false;
    isContinuing.value = false;
    refreshMemory();
    fetchCharacterSessions();
    refreshActiveLoreHits();
    scrollToBottom();
  }
}

async function continueAssistantTurn(targetIndex?: number) {
  if (isStreaming.value) return;
  const targetIdx =
    targetIndex !== undefined ? targetIndex : messages.value.map((m) => m.role).lastIndexOf('assistant');
  if (targetIdx < 0 || targetIdx >= messages.value.length) return;
  const targetMsg = messages.value[targetIdx];
  if (targetMsg.role !== 'assistant') return;

  const historyPayload = messages.value.slice(0, targetIdx + 1).map((m, i) => ({
    role: m.role,
    thought: m.thought,
    dialogue: m.dialogue,
    turn_index: m.turnIndex ?? i,
  }));

  const continuePrompt = '[Continue narrative seamlessly from where you stopped. Do not repeat previous sentences.]';
  historyPayload.push({
    role: 'user',
    thought: undefined,
    dialogue: continuePrompt,
    turn_index: historyPayload.length,
  });

  isStreaming.value = true;
  isContinuing.value = true;
  streamThought.value = '';
  streamDialogue.value = '';
  streamThoughtDurationMs.value = undefined;
  streamStartTime.value = Date.now();
  scrollToBottom();

  const streamChannel = setupProgressChannel();

  try {
    const continuationText = await safeInvoke<string>('send_chat_turn', {
      ...buildGenerationParams(),
      userMessage: continuePrompt,
      history: historyPayload,
      onProgress: streamChannel,
    });

    if (continuationText?.trim()) {
      const cleanCont = continuationText.trim();
      const sep = targetMsg.dialogue.endsWith('\n') || cleanCont.startsWith('\n') ? '' : ' ';
      targetMsg.dialogue = (targetMsg.dialogue + sep + cleanCont).trim();
      if (!targetMsg.swipes) targetMsg.swipes = [targetMsg.dialogue];
      else targetMsg.swipes[targetMsg.currentSwipe ?? 0] = targetMsg.dialogue;

      if (streamThought.value) {
        targetMsg.thought = (targetMsg.thought ? targetMsg.thought + '\n\n' : '') + streamThought.value;
        if (targetMsg.swipeThoughts && targetMsg.swipeThoughts[targetMsg.currentSwipe ?? 0] !== undefined) {
          targetMsg.swipeThoughts[targetMsg.currentSwipe ?? 0] = targetMsg.thought;
        }
      }
      targetMsg.isError = false;
      addLog('info', 'Inference', `Continued narrative turn (+${cleanCont.length} chars).`);
    }
  } catch (e: any) {
    const rawErr = String(e?.message || e);
    addLog('error', 'Continue', rawErr);
    targetMsg.isError = true;
    targetMsg.errorDetails = buildErrorDetails(
      'Continue Dialogue Turn',
      runnerStatus.value.base_url,
      runnerStatus.value.model_name,
      rawErr
    );
  } finally {
    isStreaming.value = false;
    isContinuing.value = false;
    refreshMemory();
    fetchCharacterSessions();
    refreshActiveLoreHits();
    scrollToBottom();
  }
}

async function sendMessage() {
  if (!userInput.value.trim() || isStreaming.value) return;
  const text = userInput.value.trim();
  userInput.value = '';
  nextTick(() => resizeComposer());

  const userMsgId = crypto.randomUUID();
  const nextTurnIdx = Math.max(0, messages.value[messages.value.length - 1]?.turnIndex ?? 0) + 1;
  messages.value.push({
    id: userMsgId,
    role: 'user',
    turnIndex: nextTurnIdx,
    dialogue: text,
  });

  isStreaming.value = true;
  isContinuing.value = false;
  streamThought.value = '';
  streamDialogue.value = '';
  streamThoughtDurationMs.value = undefined;
  streamStartTime.value = Date.now();
  lastTurnMessageId.value = null;
  userScrolledUp.value = false;
  scrollToBottom(true);

  const streamChannel = setupProgressChannel();
  const historyPayload = messages.value.map((m, i) => ({
    role: m.role,
    thought: m.thought,
    dialogue: m.dialogue,
    turn_index: m.turnIndex ?? i,
  }));

  try {
    const reply = await safeInvoke<string>('send_chat_turn', {
      ...buildGenerationParams(),
      userMessage: text,
      userMessageId: userMsgId,
      history: historyPayload,
      onProgress: streamChannel,
    });

    messages.value.push({
      id: lastTurnMessageId.value || crypto.randomUUID(),
      role: 'assistant',
      turnIndex: nextTurnIdx,
      thought: streamThought.value,
      thoughtDurationMs: streamThoughtDurationMs.value,
      dialogue: reply,
      swipes: [reply],
      swipeThoughts: [streamThought.value],
      currentSwipe: 0,
      showThought: false,
      isError: false,
    });
  } catch (e: any) {
    const rawErr = String(e?.message || e);
    addLog('error', 'Inference', rawErr);
    messages.value.push({
      id: crypto.randomUUID(),
      role: 'assistant',
      turnIndex: nextTurnIdx,
      dialogue: `Failed to complete turn: ${rawErr}`,
      isError: true,
      errorDetails: buildErrorDetails(
        'Send Chat Turn',
        runnerStatus.value.base_url,
        runnerStatus.value.model_name,
        rawErr
      ),
      errorCopied: false,
    });
  } finally {
    isStreaming.value = false;
    isContinuing.value = false;
    refreshMemory();
    fetchCharacterSessions();
    refreshActiveLoreHits();
    scrollToBottom();
  }
}

async function stopGeneration() {
  if (!isStreaming.value) return;
  addLog('info', 'Inference', 'User requested generation stop.');
  try {
    await safeInvoke('stop_generation');
  } catch (e: any) {
    addLog('error', 'Inference', `Failed to stop generation: ${String(e?.message || e)}`);
  }
}

async function branchFromMessage(msgIndex: number) {
  const currentSession = characterSessions.value.find((s) => s.id === activeSessionId.value);
  const baseTitle = currentSession?.title || 'Story';
  const branchTitle = `${baseTitle} (Branch #${msgIndex + 1})`;
  const upToTurn = messages.value[msgIndex]?.turnIndex ?? msgIndex;
  try {
    const newSession = await safeInvoke<ChatSessionSummary>('branch_session', {
      sourceSessionId: activeSessionId.value,
      characterId: activeCharacterId.value,
      userName: userProfile.value.name,
      upToTurn,
      title: branchTitle,
    });
    if (newSession) {
      characterSessions.value.unshift(newSession);
      addLog('info', 'Session', `Created branched timeline: "${branchTitle}"`);
      await switchChatSession(newSession);
    }
  } catch (e: any) {
    addLog('error', 'Session', `Failed to branch chat: ${String(e?.message || e)}`);
  }
}

function exportChat(format: 'json' | 'txt') {
  const charName = activeCharacter.value.name || 'Character';
  const dateStr = new Date().toISOString().slice(0, 10);
  let content = '';
  let mimeType = 'text/plain';

  if (format === 'json') {
    mimeType = 'application/json';
    content = JSON.stringify({ character: activeCharacter.value, exported_at: new Date().toISOString(), messages: messages.value }, null, 2);
  } else {
    const header = [
      '===========================================================',
      ` Offline Roleplay Engine Chat Transcript: ${charName}`,
      ` Exported: ${new Date().toLocaleString()}`,
      ` User: ${userProfile.value.name}`,
      '===========================================================\n',
    ].join('\n');
    const lines = messages.value.map((m) => {
      const sender = m.role === 'user' ? userProfile.value.name : charName;
      const thoughtPart = m.thought ? `[Inner Monologue: ${m.thought.trim()}]\n` : '';
      return `[${sender}]:\n${thoughtPart}${m.dialogue}\n`;
    });
    content = header + lines.join('\n-----------------------------------------------------------\n\n');
  }

  const blob = new Blob([content], { type: mimeType });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = `${charName.replace(/[^a-zA-Z0-9_-]/g, '_')}_chat_${dateStr}.${format}`;
  document.body.appendChild(a);
  a.click();
  document.body.removeChild(a);
  URL.revokeObjectURL(url);
  addLog('info', 'Export', `Exported chat transcript as .${format}`);
}

// Sessions
async function fetchCharacterSessions(charId?: string) {
  const targetId = charId || activeCharacterId.value;
  if (!targetId) return;
  try {
    characterSessions.value = await safeInvoke<ChatSessionSummary[]>('get_character_sessions', {
      characterId: targetId,
    });
  } catch (e) {
    console.error('Failed to fetch sessions:', e);
  }
}

async function switchChatSession(session: ChatSessionSummary) {
  if (isStreaming.value) return;
  if (session.id === activeSessionId.value && messages.value.length > 0) {
    showSessionsDrawer.value = false;
    return;
  }

  try {
    const loadedMsgs = await safeInvoke<LoadedMessage[]>('load_session_messages', { sessionId: session.id });
    activeSessionId.value = session.id;

    if (session.persona_id) {
      const match = userPersonas.value.find((p) => p.id === session.persona_id);
      if (match) {
        activePersona.value = match;
        userProfile.value.name = match.name;
        if (match.avatar_path) userProfile.value.avatar = match.avatar_path;
        userProfile.value.description = getEffectiveUserDescription();
      } else {
        await resolveActivePersonaForCurrentContext();
      }
    } else {
      await resolveActivePersonaForCurrentContext();
    }

    if (loadedMsgs && loadedMsgs.length > 0) {
      messages.value = loadedMsgs.map((m) => ({
        id: m.id,
        role: m.role,
        turnIndex: m.turn_index,
        thought: m.thought || undefined,
        dialogue: m.dialogue,
        swipes: m.swipes?.length ? m.swipes : [m.dialogue],
        swipeThoughts: m.swipe_thoughts?.length ? m.swipe_thoughts : [m.thought || ''],
        currentSwipe: m.current_swipe !== undefined ? m.current_swipe : m.swipes ? m.swipes.length - 1 : 0,
        showThought: false,
        isError: false,
      }));

      if (messages.value[0]?.role === 'user') {
        const greeting = resolveInitialGreeting(activeCharacter.value);
        messages.value.unshift({
          id: 'greeting-' + session.id,
          role: 'assistant',
          turnIndex: 0,
          dialogue: greeting,
          swipes: activeCharacter.value.alternate_greetings?.length
            ? activeCharacter.value.alternate_greetings
            : [greeting],
          swipeThoughts: ['Initial greeting'],
          currentSwipe: 0,
          showThought: false,
          isError: false,
        });
      }
    } else {
      const greeting = resolveInitialGreeting(activeCharacter.value);
      messages.value = [
        {
          id: Date.now().toString(),
          role: 'assistant',
          turnIndex: 0,
          thought: 'Resumed session.',
          dialogue: greeting,
          swipes: [greeting],
          swipeThoughts: ['Greeting'],
          currentSwipe: 0,
          showThought: false,
        },
      ];
    }

    showSessionsDrawer.value = false;
    await refreshMemory();
    await refreshActiveLoreHits();
    scrollToBottom(true);
    addLog('info', 'Session', `Resumed chat session: "${session.title}" (${messages.value.length} messages)`);
  } catch (e: any) {
    addLog('error', 'Session', `Failed to switch chat session: ${e}`);
  }
}

async function startNewChat() {
  if (isStreaming.value) return;
  try {
    const greeting = resolveInitialGreeting(activeCharacter.value);
    const summary = await safeInvoke<ChatSessionSummary>('create_new_session', {
      characterId: activeCharacterId.value,
      characterName: activeCharacter.value.name,
      userName: activePersona.value ? activePersona.value.name : userProfile.value.name,
      userDescription: getEffectiveUserDescription(),
      personaId: activePersona.value ? activePersona.value.id : null,
      initialGreeting: greeting,
    });

    activeSessionId.value = summary.id;
    const swipesList = activeCharacter.value.alternate_greetings?.length
      ? [greeting, ...activeCharacter.value.alternate_greetings.filter((g) => g !== greeting)]
      : [greeting];

    messages.value = [
      {
        id: Date.now().toString(),
        role: 'assistant',
        turnIndex: 0,
        thought: 'Character initialized for fresh roleplay session.',
        dialogue: greeting,
        swipes: swipesList,
        swipeThoughts: swipesList.map(() => 'Character greeting'),
        currentSwipe: 0,
        showThought: false,
      },
    ];

    await fetchCharacterSessions();
    await refreshMemory();
    await refreshActiveLoreHits();
    showSessionsDrawer.value = false;
    scrollToBottom(true);
    addLog('info', 'Session', `Created new chat session: "${summary.title}"`);
  } catch (e: any) {
    addLog('error', 'Session', `Failed to create new chat session: ${e}`);
  }
}

function handleRenameSession(session: ChatSessionSummary) {
  askPrompt('Rename Chat Session', 'Choose a memorable title for this roleplay timeline:', session.title, async (newTitle) => {
    if (!newTitle || newTitle === session.title) return;
    try {
      await safeInvoke('rename_session', { sessionId: session.id, title: newTitle });
      session.title = newTitle;
      addLog('info', 'Session', `Renamed chat to: "${newTitle}"`);
    } catch (e: any) {
      addLog('error', 'Session', `Failed to rename chat: ${e}`);
    }
  });
}

function handleDeleteSession(session: ChatSessionSummary) {
  askConfirm(
    'Delete Chat',
    `Are you sure you want to delete "${session.title}"? This conversation history cannot be recovered.`,
    async () => {
      try {
        await safeInvoke('delete_session', { sessionId: session.id });
        characterSessions.value = characterSessions.value.filter((s) => s.id !== session.id);
        addLog('info', 'Session', `Deleted chat session: "${session.title}"`);
        if (session.id === activeSessionId.value) {
          if (characterSessions.value.length > 0) await switchChatSession(characterSessions.value[0]);
          else await startNewChat();
        }
      } catch (e: any) {
        addLog('error', 'Session', `Failed to delete session: ${e}`);
      }
    }
  );
}

// Importer
async function importCardFromUrl() {
  if (!cardUrlInput.value.trim() || isImporting.value) return;
  isImporting.value = true;
  importError.value = '';
  try {
    const card = await safeInvoke<CharacterCard>('import_card_from_url', {
      url: cardUrlInput.value.trim(),
    });
    applyLoadedCard(card);
    await fetchSavedCharacters();
    addLog('info', 'Importer', `Successfully imported character card from URL: ${card.name}`);
    cardUrlInput.value = '';
    showImportModal.value = false;
    currentView.value = 'chat';
  } catch (e: any) {
    importError.value = String(e?.message || e);
    addLog('error', 'Importer', `Failed to import character from URL: ${importError.value}`);
  } finally {
    isImporting.value = false;
  }
}

async function importCharacterJson() {
  if (!jsonInputText.value.trim() || isImporting.value) return;
  isImporting.value = true;
  importError.value = '';
  try {
    const card = await safeInvoke<CharacterCard>('import_character_from_json', { jsonText: jsonInputText.value.trim() });
    applyLoadedCard(card);
    await fetchSavedCharacters();
    addLog('info', 'Importer', `Successfully imported character from JSON: ${card.name}`);
    jsonInputText.value = '';
    showImportModal.value = false;
    currentView.value = 'chat';
  } catch (e: any) {
    const raw = String(e?.message || e);
    importError.value = `JSON Parsing Error: ${raw}`;
    addLog('error', 'Importer', `Failed to parse character JSON: ${raw}`);
  } finally {
    isImporting.value = false;
  }
}

async function processCardFile(file: File) {
  isImporting.value = true;
  importError.value = '';
  try {
    const isPng = file.name.toLowerCase().endsWith('.png') || file.type === 'image/png';
    const text = isPng ? await extractCardJsonFromPngFile(file) : await file.text();
    const card = await safeInvoke<CharacterCard>('import_character_from_json', { jsonText: text });
    applyLoadedCard(card);
    await fetchSavedCharacters();
    addLog('info', 'Importer', `Loaded character card file: ${card.name}`);
    showImportModal.value = false;
    currentView.value = 'chat';
  } catch (e: any) {
    const raw = String(e?.message || e);
    importError.value = `File Parsing Error: ${raw}`;
    addLog('error', 'Importer', `Failed to parse uploaded card file: ${raw}`);
  } finally {
    isImporting.value = false;
  }
}

function handleFileUpload(event: Event) {
  const target = event.target as HTMLInputElement;
  if (target.files?.[0]) processCardFile(target.files[0]);
}

function handleFileDrop(event: DragEvent) {
  const file = event.dataTransfer?.files?.[0];
  if (file) processCardFile(file);
}

async function autoImportFromClipboard() {
  clipboardAutoImporting.value = true;
  importError.value = '';
  try {
    const text = await navigator.clipboard.readText();
    if (!text?.trim()) {
      importError.value = 'Clipboard is empty! Copy character JSON first, then try again.';
      return;
    }
    const card = await safeInvoke<CharacterCard>('import_character_from_json', { jsonText: text.trim() });
    applyLoadedCard(card);
    await fetchSavedCharacters();
    showImportModal.value = false;
    currentView.value = 'chat';
    addLog('info', 'Importer', `Auto-imported character from clipboard: ${card.name}`);
  } catch (e: any) {
    importError.value = `Clipboard Data is not valid Character JSON.\n\nDetails: ${String(e?.message || e)}`;
  } finally {
    clipboardAutoImporting.value = false;
  }
}

async function copyImportErrorReport() {
  try {
    await navigator.clipboard.writeText(`Target: ${cardUrlInput.value}\nError:\n${importError.value}`);
  } catch {}
}

// Memory & Runner
async function refreshMemory() {
  try {
    coreMemory.value = await safeInvoke<CoreMemory>('get_current_core_memory');
  } catch {}
}

async function refreshRunnerStatus() {
  isScanningModels.value = true;
  try {
    const status = await safeInvoke<RunnerStatus>('get_runner_status');
    runnerStatus.value = {
      ...status,
      available_models: status.available_models || [],
    };
    if (runnerStatus.value.model_name) {
      customModelInput.value = runnerStatus.value.model_name;
    }
    const savedModel = localStorage.getItem('ore_model_name');
    if (savedModel && runnerStatus.value.available_models?.includes(savedModel) && runnerStatus.value.model_name !== savedModel) {
      selectModel(savedModel);
    }
  } catch (e: any) {
    runnerStatus.value.is_online = false;
    runnerStatus.value.connection_error = String(e?.message || e);
    addLog('error', 'Runner', `Failed to refresh runner models: ${String(e?.message || e)}`);
  } finally {
    isScanningModels.value = false;
  }
}

async function selectModel(name: string) {
  if (!name?.trim()) return;
  const trimmed = name.trim();
  customModelInput.value = trimmed;
  try {
    const updated = await safeInvoke<RunnerStatus>('set_runner_config', {
      baseUrl: runnerStatus.value.base_url,
      modelName: trimmed,
      apiToken: apiToken.value.trim() || null,
    });
    runnerStatus.value = {
      ...updated,
      available_models: updated.available_models?.length ? updated.available_models : runnerStatus.value.available_models,
    };
    localStorage.setItem('ore_model_name', trimmed);
    addLog('info', 'Runner', `Switched active model to: ${trimmed}`);
  } catch (e: any) {
    addLog('error', 'Runner', `Failed to switch model: ${String(e?.message || e)}`);
  }
}

async function updateRunnerConfig() {
  try {
    const targetModel = customModelInput.value.trim() || runnerStatus.value.model_name;
    const updated = await safeInvoke<RunnerStatus>('set_runner_config', {
      baseUrl: runnerStatus.value.base_url,
      modelName: targetModel,
      apiToken: apiToken.value.trim() || null,
    });
    runnerStatus.value = {
      ...updated,
      available_models: updated.available_models?.length ? updated.available_models : runnerStatus.value.available_models,
    };
    addLog('info', 'Runner', `Updated endpoint: ${runnerStatus.value.base_url}`);
  } catch (e: any) {
    addLog('error', 'Runner', `Failed to update runner config: ${String(e?.message || e)}`);
  }
}

function openSettings(tab: 'generation' | 'prompt' | 'persona' | 'display' = 'generation') {
  settingsInitialTab.value = tab;
  showSettingsModal.value = true;
  if (tab === 'generation') refreshRunnerStatus();
}

// Lorebooks
async function fetchLorebooks() {
  try {
    const list = await safeInvoke<Lorebook[]>('get_lorebooks');
    allLorebooks.value = list;
    if (list.length > 0 && (!selectedLorebook.value || !list.some((b) => b.id === selectedLorebook.value?.id))) {
      await selectLorebook(list[0]);
    }
  } catch (e) {
    console.error('Failed to fetch lorebooks:', e);
  }
}

async function selectLorebook(book: Lorebook) {
  selectedLorebook.value = book;
  editingEntry.value = null;
  isEditingNewEntry.value = false;
  try {
    lorebookEntries.value = await safeInvoke<LorebookEntry[]>('get_lorebook_entries', { lorebookId: book.id });
  } catch {
    lorebookEntries.value = [];
  }
}

async function createNewLorebook() {
  const newBook: Lorebook = {
    id: crypto.randomUUID(),
    name: 'New World Lore',
    description: 'World knowledge and keyword trigger collection',
    entry_count: 0,
    created_at: Date.now(),
    updated_at: Date.now(),
  };
  try {
    const saved = await safeInvoke<Lorebook>('save_lorebook', { lorebook: newBook });
    await fetchLorebooks();
    if (saved) await selectLorebook(saved);
    addLog('info', 'Lorebook', `Created lorebook "${saved?.name || newBook.name}"`);
  } catch (e: any) {
    addLog('error', 'Lorebook', `Failed to create lorebook: ${e}`);
  }
}

async function saveSelectedLorebook() {
  if (!selectedLorebook.value) return;
  try {
    await safeInvoke('save_lorebook', { lorebook: selectedLorebook.value });
    await fetchLorebooks();
  } catch (e: any) {
    addLog('error', 'Lorebook', `Failed to save lorebook: ${e}`);
  }
}

function deleteSelectedLorebook(id: string) {
  askConfirm('Delete Lorebook', 'Delete this lorebook and all of its entries permanently?', async () => {
    try {
      await safeInvoke('delete_lorebook', { id });
      selectedLorebook.value = null;
      editingEntry.value = null;
      await fetchLorebooks();
      addLog('info', 'Lorebook', 'Deleted lorebook');
    } catch (e: any) {
      addLog('error', 'Lorebook', `Failed to delete lorebook: ${e}`);
    }
  });
}

function startCreateEntry() {
  if (!selectedLorebook.value) return;
  editingEntry.value = {
    id: crypto.randomUUID(),
    lorebook_id: selectedLorebook.value.id,
    name: 'New Lore Entry',
    enabled: true,
    constant: false,
    keys: ['keyword1'],
    secondary_keys: [],
    selective_logic: 'and_any',
    case_sensitive: false,
    match_whole_words: false,
    exclude_recursion: false,
    prevent_further_recursion: false,
    priority: 100,
    insertion_order: 100,
    position: 'after_char_defs',
    content: '',
  };
  isEditingNewEntry.value = true;
}

function editExistingEntry(entry: LorebookEntry) {
  editingEntry.value = JSON.parse(JSON.stringify(entry));
  isEditingNewEntry.value = false;
}

async function saveCurrentEntry() {
  if (!editingEntry.value || !selectedLorebook.value) return;
  try {
    await safeInvoke('save_lorebook_entry', { entry: editingEntry.value });
    lorebookEntries.value = await safeInvoke<LorebookEntry[]>('get_lorebook_entries', {
      lorebookId: selectedLorebook.value.id,
    });
    editingEntry.value = null;
    isEditingNewEntry.value = false;
    await fetchLorebooks();
  } catch (e: any) {
    addLog('error', 'Lorebook', `Failed to save entry: ${e}`);
  }
}

function deleteCurrentEntry(id: string) {
  askConfirm('Delete Lore Entry', 'Delete this lorebook entry permanently?', async () => {
    try {
      await safeInvoke('delete_lorebook_entry', { id });
      if (selectedLorebook.value) {
        lorebookEntries.value = await safeInvoke<LorebookEntry[]>('get_lorebook_entries', {
          lorebookId: selectedLorebook.value.id,
        });
      }
      editingEntry.value = null;
      await fetchLorebooks();
    } catch (e: any) {
      addLog('error', 'Lorebook', `Failed to delete entry: ${e}`);
    }
  });
}

async function importLorebookJsonFile(e: Event) {
  const input = e.target as HTMLInputElement;
  if (!input.files?.[0]) return;
  try {
    const text = await input.files[0].text();
    const imported = await safeInvoke<Lorebook>('import_lorebook_json', { jsonContent: text });
    await fetchLorebooks();
    if (imported) await selectLorebook(imported);
    addLog('info', 'Lorebook', `Imported lorebook "${imported?.name || 'World Info'}"`);
  } catch (err: any) {
    addLog('error', 'Lorebook', `Failed to import World Info JSON: ${err}`);
  } finally {
    input.value = '';
  }
}

async function fetchCharacterLorebooks(charId: string) {
  if (!charId) return;
  try {
    attachedCharacterLorebooks.value = await safeInvoke<Lorebook[]>('get_character_lorebooks', {
      characterId: charId,
    });
  } catch {
    attachedCharacterLorebooks.value = [];
  }
}

async function attachLorebookToActiveChar(lorebookId: string) {
  const charId = viewingCardId.value || activeCharacterId.value;
  if (!charId || !lorebookId) return;
  try {
    await safeInvoke('attach_lorebook_to_character', { characterId: charId, lorebookId });
    await fetchCharacterLorebooks(charId);
    await refreshActiveLoreHits();
    addLog('info', 'Lorebook', 'Attached lorebook to character');
  } catch (e: any) {
    addLog('error', 'Lorebook', `Failed to attach lorebook: ${e}`);
  }
}

async function detachLorebookFromActiveChar(lorebookId: string) {
  const charId = viewingCardId.value || activeCharacterId.value;
  if (!charId || !lorebookId) return;
  try {
    await safeInvoke('detach_lorebook_from_character', { characterId: charId, lorebookId });
    await fetchCharacterLorebooks(charId);
    await refreshActiveLoreHits();
    addLog('info', 'Lorebook', 'Detached lorebook from character');
  } catch (e: any) {
    addLog('error', 'Lorebook', `Failed to detach lorebook: ${e}`);
  }
}

async function testTriggersLive() {
  if (!lorebookTestText.value.trim()) {
    simulatedActivatedLore.value = [];
    return;
  }
  isTestingLorebook.value = true;
  try {
    simulatedActivatedLore.value = await safeInvoke<ActivatedLore[]>('test_lorebook_activation', {
      lorebookId: selectedLorebook.value?.id || null,
      characterId: viewingCardId.value || activeCharacterId.value || null,
      testText: lorebookTestText.value,
    });
  } catch {
    simulatedActivatedLore.value = [];
  } finally {
    isTestingLorebook.value = false;
  }
}

async function refreshActiveLoreHits() {
  const recentText = messages.value
    .slice(-4)
    .map((m) => m.dialogue)
    .join('\n');
  if (!recentText.trim()) {
    activeLoreHits.value = [];
    return;
  }
  try {
    activeLoreHits.value = await safeInvoke<ActivatedLore[]>('test_lorebook_activation', {
      lorebookId: null,
      characterId: activeCharacterId.value || null,
      testText: recentText,
    });
  } catch {
    activeLoreHits.value = [];
  }
}

async function openLorebookManagerModal(bookId?: string) {
  await fetchLorebooks();
  if (bookId) {
    const found = allLorebooks.value.find((b) => b.id === bookId);
    if (found) await selectLorebook(found);
  }
  showLorebookModal.value = true;
}

// Composer quick cues
function insertActionCue(prefix: string, suffix = '') {
  const el = composerTextareaRef.value;
  if (!el) {
    userInput.value = userInput.value ? `${userInput.value} ${prefix}${suffix}` : `${prefix}${suffix}`;
    return;
  }
  const start = el.selectionStart;
  const end = el.selectionEnd;
  const selected = userInput.value.slice(start, end);
  userInput.value = userInput.value.slice(0, start) + prefix + selected + suffix + userInput.value.slice(end);
  nextTick(() => {
    el.focus();
    const caret = start + prefix.length + selected.length;
    el.setSelectionRange(caret, caret);
    resizeComposer();
  });
}

function applyLettaQuickEdit(payload: { mood: string; location: string; charAttire: string; userAttire: string }) {
  coreMemory.value.current_mood = payload.mood;
  coreMemory.value.current_scene_location = payload.location;
  coreMemory.value.character_attire = payload.charAttire;
  coreMemory.value.user_attire = payload.userAttire;
  showLettaQuickEdit.value = false;
  addLog('info', 'Memory', 'Updated Letta core working state live');
}

// Global keyboard shortcuts (Properly cleaned up on unmount!)
function handleGlobalKeydown(e: KeyboardEvent) {
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
    e.preventDefault();
    showCommandPalette.value = !showCommandPalette.value;
    commandQuery.value = '';
  } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'j') {
    e.preventDefault();
    if (currentView.value === 'chat') isZenMode.value = !isZenMode.value;
  } else if (e.altKey && (e.key === 'ArrowLeft' || e.key === 'ArrowRight') && currentView.value === 'chat' && !isStreaming.value) {
    const idx = latestAssistantIndex.value;
    if (idx !== -1) {
      e.preventDefault();
      const msg = messages.value[idx];
      if (e.key === 'ArrowLeft') prevSwipe(msg);
      else nextSwipe(msg);
    }
  } else if (e.key === 'Escape') {
    if (confirmModal.value.show) confirmModal.value.show = false;
    else if (showCommandPalette.value) showCommandPalette.value = false;
    else if (showLorebookModal.value) showLorebookModal.value = false;
    else if (showSettingsModal.value) showSettingsModal.value = false;
    else if (showPersonaModal.value) showPersonaModal.value = false;
    else if (showCharacterSheetModal.value) showCharacterSheetModal.value = false;
    else if (showImportModal.value) showImportModal.value = false;
    else if (showLogsModal.value) showLogsModal.value = false;
    else if (showCharacterLibrary.value) showCharacterLibrary.value = false;
    else if (showSessionsDrawer.value) showSessionsDrawer.value = false;
    else if (showLettaQuickEdit.value) showLettaQuickEdit.value = false;
    else if (hoveredCard.value) hoveredCard.value = null;
    else if (isZenMode.value) isZenMode.value = false;
    else if (isStreaming.value) {
      e.preventDefault();
      stopGeneration();
    }
  }
}

onMounted(async () => {
  window.addEventListener('keydown', handleGlobalKeydown);
  refreshRunnerStatus();
  await fetchUserPersonas();
  await fetchLorebooks();
  await fetchSavedCharacters();
  await resolveActivePersonaForCurrentContext();

  const savedCharId = localStorage.getItem('ore_active_character_id');
  const matchedChar = savedCharacters.value.find((c) => c.id === savedCharId);
  if (matchedChar) {
    await selectSavedCharacter(matchedChar);
  } else if (savedCharacters.value.length > 0) {
    await selectSavedCharacter(savedCharacters.value[0]);
  }
});

onUnmounted(() => {
  window.removeEventListener('keydown', handleGlobalKeydown);
  if (hoverTimer) clearTimeout(hoverTimer);
  if (scrollRafId !== null) cancelAnimationFrame(scrollRafId);
});
</script>

<template>
  <div
    class="flex flex-col h-screen w-screen overflow-hidden transition-colors"
    :style="{ ...themeStyles, backgroundColor: currentTheme.bgMain, color: currentTheme.textMain }"
  >
    <!-- GLOBAL TOP NAVIGATION BAR -->
    <header
      v-show="!isZenMode"
      class="h-14 border-b px-3 sm:px-5 flex items-center justify-between select-none z-30 flex-shrink-0 transition-colors gap-2 overflow-hidden"
      :style="{ backgroundColor: currentTheme.bgSidebar, borderColor: currentTheme.borderColor }"
    >
      <div class="flex items-center gap-3 sm:gap-5 min-w-0 flex-1 overflow-hidden">
        <!-- Brand Logo -->
        <button
          type="button"
          @click="currentView = 'home'"
          class="flex items-center gap-2 cursor-pointer group select-none flex-shrink-0 text-left"
          title="Return to Home / Character Explore"
        >
          <div
            class="w-8 h-8 rounded-xl flex items-center justify-center shadow-md group-hover:scale-105 transition-transform flex-shrink-0"
            :style="{ background: `linear-gradient(135deg, ${currentTheme.accentColor}, #9333ea)` }"
          >
            <Sparkles class="w-4 h-4 text-white" />
          </div>
          <div>
            <div class="text-sm font-extrabold text-white tracking-wide flex items-center gap-1.5">
              <span>Offline</span>
              <span class="font-normal" :style="{ color: currentTheme.accentColor }">Roleplay</span>
            </div>
            <div class="text-[9px] text-gray-400 font-mono tracking-tight uppercase hidden md:block">
              Roleplay Engine
            </div>
          </div>
        </button>

        <div class="h-6 w-px bg-[#26282d] hidden md:block flex-shrink-0"></div>

        <!-- Navigation Tabs -->
        <nav class="flex items-center gap-1.5 overflow-x-auto no-scrollbar min-w-0" aria-label="Primary navigation">
          <button
            type="button"
            @click="currentView = 'home'"
            class="px-3 py-1.5 rounded-xl text-xs font-semibold flex items-center gap-1.5 sm:gap-2 transition-all flex-shrink-0"
            :class="
              currentView === 'home'
                ? 'bg-pink-600/20 text-pink-300 border border-pink-500/50 shadow-sm'
                : 'text-gray-400 hover:text-white hover:bg-[#1a1b1e] border border-transparent'
            "
          >
            <Compass class="w-4 h-4 text-pink-400 flex-shrink-0" />
            <span class="hidden sm:inline">Explore Bots</span>
            <span class="px-1.5 py-0.5 rounded-full bg-[#202126] text-gray-300 text-[10px] font-mono">
              {{ savedCharacters.length }}
            </span>
          </button>

          <button
            v-if="viewingCard"
            type="button"
            @click="currentView = 'character-page'"
            class="px-3 py-1.5 rounded-xl text-xs font-semibold flex items-center gap-2 transition-all max-w-[140px] sm:max-w-[200px] flex-shrink-0"
            :class="
              currentView === 'character-page'
                ? 'bg-pink-600/20 text-pink-300 border border-pink-500/50 shadow-sm'
                : 'text-gray-400 hover:text-white hover:bg-[#1a1b1e] border border-transparent'
            "
            :title="viewingCard.name"
          >
            <BookOpen class="w-4 h-4 text-pink-400 flex-shrink-0" />
            <span class="truncate">Card: {{ viewingCard.name }}</span>
          </button>

          <button
            type="button"
            @click="currentView = 'chat'"
            class="px-3 py-1.5 rounded-xl text-xs font-semibold flex items-center gap-2 transition-all max-w-[150px] sm:max-w-[220px] flex-shrink-0"
            :class="
              currentView === 'chat'
                ? 'bg-pink-600/20 text-pink-300 border border-pink-500/50 shadow-sm'
                : 'text-gray-400 hover:text-white hover:bg-[#1a1b1e] border border-transparent'
            "
            :title="`Active Roleplay with ${activeCharacter.name}`"
          >
            <MessageSquare class="w-4 h-4 text-pink-400 flex-shrink-0" />
            <span class="truncate">Chat: {{ activeCharacter.name }}</span>
            <span v-if="messages.length > 0" class="w-2 h-2 rounded-full bg-emerald-400 flex-shrink-0"></span>
          </button>

          <button
            type="button"
            @click="showPersonaModal = true"
            class="px-2.5 sm:px-3 py-1.5 rounded-xl text-xs font-semibold flex items-center gap-1.5 sm:gap-2 transition-all text-gray-400 hover:text-white hover:bg-[#1a1b1e] border border-transparent flex-shrink-0"
            title="User Persona Profiles"
          >
            <div class="w-4 h-4 rounded-full overflow-hidden bg-pink-950/40 border border-pink-500/40 flex items-center justify-center flex-shrink-0">
              <img v-if="activePersona?.avatar_path" :src="activePersona.avatar_path" class="w-full h-full object-cover" />
              <User v-else class="w-2.5 h-2.5 text-pink-400" />
            </div>
            <span class="truncate max-w-[90px] sm:max-w-[120px]">{{ activePersona ? activePersona.name : 'Persona' }}</span>
            <span class="px-1.5 py-0.5 rounded-full bg-[#202126] text-pink-400 text-[10px] font-mono">
              {{ userPersonas.length }}
            </span>
          </button>
        </nav>
      </div>

      <!-- Right Actions & Runner Status -->
      <div class="flex items-center gap-1.5 sm:gap-2 flex-shrink-0">
        <button
          type="button"
          @click="openLorebookManagerModal()"
          class="px-2.5 sm:px-3 py-1.5 rounded-xl bg-[#18191d] hover:bg-[#202126] border border-[#2b2d35] text-xs font-semibold flex items-center gap-1.5 text-gray-300 hover:text-white transition-all shadow-sm flex-shrink-0"
          title="World Info & Lorebook Engine"
        >
          <BookMarked class="w-3.5 h-3.5 text-pink-400 flex-shrink-0" />
          <span class="hidden xl:inline">Lorebooks</span>
          <span v-if="allLorebooks.length > 0" class="px-1.5 py-0.5 rounded-full bg-[#202126] text-pink-300 text-[10px] font-mono">
            {{ allLorebooks.length }}
          </span>
        </button>

        <button
          type="button"
          @click="showCommandPalette = true; commandQuery = ''"
          class="px-2 sm:px-2.5 py-1.5 rounded-xl bg-[#18191d] hover:bg-[#202126] border border-[#2b2d35] text-[11px] font-mono text-gray-400 hover:text-white transition-all flex items-center gap-1 shadow-sm flex-shrink-0"
          title="Global Command Palette (Ctrl+K)"
        >
          <Command class="w-3 h-3 text-pink-400" />
          <span class="hidden lg:inline text-[10px] text-gray-500">Ctrl+K</span>
        </button>

        <button
          type="button"
          @click="showImportModal = true; importError = ''"
          class="px-2.5 sm:px-3 py-1.5 rounded-xl bg-pink-600 hover:bg-pink-500 text-white text-xs font-semibold flex items-center gap-1.5 shadow-md transition-all flex-shrink-0"
        >
          <Upload class="w-3.5 h-3.5" />
          <span class="hidden sm:inline">Import Bot</span>
        </button>

        <!-- Honest Local LLM Server Status Pill -->
        <button
          type="button"
          @click="openSettings('generation')"
          class="flex items-center gap-1.5 px-2 sm:px-2.5 py-1.5 rounded-xl bg-[#18191d] hover:bg-[#202126] border text-xs cursor-pointer transition-all shadow-sm flex-shrink-0"
          :class="runnerIsOnline ? 'border-[#2b2d35]' : 'border-amber-500/40'"
          :title="runnerIsOnline ? `Connected to ${runnerStatus.base_url}` : `LLM Offline (${runnerStatus.base_url}) — Click to configure`"
        >
          <span
            class="w-2 h-2 rounded-full flex-shrink-0"
            :class="runnerIsOnline ? 'bg-emerald-400 animate-pulse' : 'bg-amber-400'"
          ></span>
          <span class="text-gray-200 font-medium hidden md:inline">
            {{ runnerIsOnline ? 'LLM:' : 'Offline:' }}
          </span>
          <span class="font-mono text-[11px] truncate max-w-[80px] sm:max-w-[110px]" :class="runnerIsOnline ? 'text-pink-300' : 'text-amber-300'">
            {{ runnerStatus.model_name }}
          </span>
          <ChevronDown class="w-3 h-3 text-gray-500 flex-shrink-0" />
        </button>

        <button
          type="button"
          @click="openSettings('display')"
          aria-label="Generation & Display Settings"
          class="p-2 rounded-xl bg-[#18191d] hover:bg-[#202126] border border-[#2b2d35] text-gray-300 hover:text-white transition-all shadow-sm flex-shrink-0"
          title="Generation & Display Settings"
        >
          <Sliders class="w-4 h-4 text-pink-400" />
        </button>

        <button
          type="button"
          @click="showLogsModal = true"
          aria-label="System Diagnostic Logs"
          class="p-2 rounded-xl bg-[#18191d] hover:bg-[#202126] border border-[#2b2d35] text-gray-300 hover:text-white transition-all shadow-sm flex-shrink-0"
          title="System Diagnostic Logs"
        >
          <Terminal class="w-4 h-4 text-emerald-400" />
        </button>
      </div>
    </header>

    <!-- MAIN WORKSPACE -->
    <div class="flex-1 flex overflow-hidden relative">
      <!-- VIEW 1: HOME -->
      <ExploreHomeView
        v-show="currentView === 'home'"
        :currentTheme="currentTheme"
        :homeSearchQuery="homeSearchQuery"
        :homeDensity="homeDensity"
        :homeTags="homeTags"
        :tagFilterState="tagFilterState"
        :activeTagFilterCount="activeTagFilterCount"
        :filteredCharacters="filteredHomeCharacters"
        :totalCharacterCount="savedCharacters.length"
        :getAvatar="getCardAvatar"
        @update:homeSearchQuery="homeSearchQuery = $event"
        @update:homeDensity="homeDensity = $event"
        @toggle-tag="toggleTagFilter"
        @clear-filters="clearTagFilters"
        @open-import="showImportModal = true; importError = ''"
        @open-character="openCharacterPage"
        @quick-chat="quickStartChat"
        @card-hover-enter="onCardMouseEnter"
        @card-hover-leave="onCardMouseLeave"
      />

      <!-- VIEW 2: CHARACTER PROFILE -->
      <CharacterProfileView
        v-show="currentView === 'character-page'"
        :currentTheme="currentTheme"
        :viewingCard="viewingCard"
        :viewingCardId="viewingCardId"
        :avatarUrl="getCardAvatar(viewingCard)"
        :swipes="viewingCardSwipes"
        :sessions="viewingCardSessions"
        :allLorebooks="allLorebooks"
        :attachedLorebooks="attachedCharacterLorebooks"
        :visualModel="currentVisualModel"
        :activeModelId="runnerStatus.model_name"
        :availableModels="runnerStatus.available_models"
        :resolvedDialogueColor="resolvedDialogueColor"
        :resolvedActionColor="resolvedActionColor"
        @back="currentView = 'home'"
        @start-chat="startChatFromPage"
        @start-new-chat="startNewChatFromPage"
        @start-chat-greeting="startChatWithSelectedGreeting"
        @edit-sheet="openCharacterSheetModal(true)"
        @copy-json="copyViewingCardJson"
        @delete-card="deleteViewingCardFromPage"
        @resume-session="resumeSessionFromPage"
        @open-lorebook-manager="openLorebookManagerModal"
        @attach-lorebook="attachLorebookToActiveChar"
        @detach-lorebook="detachLorebookFromActiveChar"
        @update:visualModel="currentVisualModel = $event"
        @visual-saved="onVisualModelSaved"
      />

      <!-- VIEW 3: ACTIVE CHAT -->
      <div v-show="currentView === 'chat'" class="flex-1 flex overflow-hidden relative">
        <!-- Floating Exit Zen Mode -->
        <div v-if="isZenMode" class="fixed top-4 right-6 z-40">
          <button
            type="button"
            @click="isZenMode = false"
            class="bg-black/80 hover:bg-black text-gray-200 hover:text-white border border-pink-500/50 px-3.5 py-1.5 rounded-full text-xs font-semibold backdrop-blur-md flex items-center gap-2 shadow-2xl transition-all"
          >
            <Glasses class="w-3.5 h-3.5 text-pink-400" />
            <span>Exit Zen Mode</span>
            <span class="text-[10px] text-gray-400 font-mono">(Esc)</span>
          </button>
        </div>

        <!-- Left Character & Memory Sidebar -->
        <aside
          v-show="!isZenMode && showChatSidebar"
          class="w-80 flex-shrink-0 border-r flex flex-col justify-between p-4 select-none transition-colors"
          :style="{ backgroundColor: currentTheme.bgSidebar, borderColor: currentTheme.borderColor }"
        >
          <div class="space-y-4 overflow-y-auto pr-1 custom-scrollbar">
            <button
              type="button"
              @click="showCharacterLibrary = true; fetchSavedCharacters()"
              class="w-full py-2.5 px-3 bg-gradient-to-r from-pink-950/40 via-[#1a1b1e] to-purple-950/30 hover:from-pink-900/50 hover:to-purple-900/40 text-white border border-pink-500/40 rounded-xl text-xs font-semibold flex items-center justify-between transition-all shadow-md"
            >
              <span class="flex items-center gap-2">
                <Users class="w-4 h-4 text-pink-400" />
                <span>Character Library</span>
              </span>
              <span class="px-2 py-0.5 rounded-full bg-pink-500/25 text-pink-300 text-[10px] font-mono border border-pink-500/40 font-bold">
                {{ savedCharacters.length }} Bots
              </span>
            </button>

            <!-- Avatar & Identity -->
            <div class="relative group">
              <img
                v-if="getCardAvatar(activeCharacter)"
                :src="getCardAvatar(activeCharacter)"
                :alt="activeCharacter.name"
                class="w-full h-56 object-cover rounded-xl border border-[#2c2e33] shadow-lg"
              />
              <div v-else class="w-full h-56 rounded-xl border border-[#2c2e33] bg-[#0d0e10] flex items-center justify-center text-gray-500 shadow-lg">
                <User class="w-16 h-16 text-pink-400/40" />
              </div>
              <div class="absolute inset-0 bg-gradient-to-t from-[#121316] via-transparent to-transparent rounded-xl"></div>

              <button
                type="button"
                @click="showCharacterLibrary = true; fetchSavedCharacters()"
                class="absolute top-2.5 right-2.5 px-2 py-1 rounded-lg bg-black/60 hover:bg-black/80 backdrop-blur text-pink-300 border border-pink-500/30 text-[10px] font-semibold flex items-center gap-1"
              >
                <Users class="w-3 h-3 text-pink-400" />
                <span>Switch Bot</span>
              </button>

              <button
                type="button"
                @click="openCharacterSheetModal(false)"
                class="absolute top-2.5 left-2.5 px-2 py-1 rounded-lg bg-black/60 hover:bg-black/80 backdrop-blur text-amber-300 border border-amber-500/30 text-[10px] font-semibold flex items-center gap-1"
              >
                <Sparkles class="w-3 h-3 text-amber-400" />
                <span>Attire & Sheet</span>
              </button>

              <div class="absolute bottom-3 left-3 right-3">
                <h2 class="text-xl font-bold text-white tracking-wide truncate">{{ activeCharacter.name }}</h2>
                <div class="flex items-center gap-2 mt-1">
                  <span class="text-xs px-2 py-0.5 rounded-full bg-pink-500/20 text-pink-400 border border-pink-500/30 font-medium">
                    {{ coreMemory.intimacy_stage }}
                  </span>
                  <span class="text-xs text-gray-400">Turn #{{ messages.length }}</span>
                </div>
              </div>
            </div>

            <!-- Trust Meter -->
            <div class="bg-[#1a1b1e] p-3 rounded-xl border border-[#2c2e33] space-y-2.5">
              <div class="flex justify-between items-center text-xs">
                <span class="text-gray-400 flex items-center gap-1.5 font-medium">
                  <Shield class="w-3.5 h-3.5 text-pink-400" />
                  <span>Trust Dynamics</span>
                </span>
                <span class="text-[10px] px-2 py-0.5 rounded-full font-bold border" :class="[trustTier.bg, trustTier.color, trustTier.border]">
                  {{ trustTier.badge }}
                </span>
              </div>
              <div class="w-full h-2 bg-[#121316] rounded-full overflow-hidden p-0.5 border border-[#26282e]">
                <div
                  class="h-full rounded-full transition-all duration-700"
                  :class="
                    coreMemory.trust_score < -40
                      ? 'bg-red-500'
                      : coreMemory.trust_score < -10
                        ? 'bg-orange-500'
                        : coreMemory.trust_score < 25
                          ? 'bg-slate-400'
                          : coreMemory.trust_score < 60
                            ? 'bg-emerald-500'
                            : coreMemory.trust_score < 85
                              ? 'bg-cyan-500'
                              : 'bg-gradient-to-r from-pink-500 to-purple-500'
                  "
                  :style="{ width: `${Math.max(6, Math.min(100, ((coreMemory.trust_score + 100) / 200) * 100))}%` }"
                ></div>
              </div>
              <div class="flex justify-between items-center text-[10px] text-gray-400 font-mono">
                <span>Score: {{ coreMemory.trust_score > 0 ? '+' : '' }}{{ coreMemory.trust_score.toFixed(1) }}</span>
                <span class="text-pink-300 font-medium">Stage: {{ coreMemory.intimacy_stage }}</span>
              </div>
            </div>

            <!-- Cognitive State & Wardrobe -->
            <div class="bg-[#1a1b1e] p-3.5 rounded-xl border border-[#2c2e33] space-y-3 text-xs">
              <div class="flex justify-between items-center">
                <span class="text-[10px] tracking-wider text-pink-400 uppercase font-bold flex items-center gap-1.5">
                  <Brain class="w-3.5 h-3.5 text-pink-400" />
                  <span>Cognitive State</span>
                </span>
                <button
                  type="button"
                  @click="showLettaQuickEdit = true"
                  class="text-[10px] text-gray-400 hover:text-pink-300 hover:bg-[#25262c] px-2 py-0.5 rounded border border-[#2c2e33] flex items-center gap-1"
                >
                  <Pencil class="w-2.5 h-2.5" />
                  <span>Edit</span>
                </button>
              </div>

              <div>
                <div class="text-[10px] text-gray-400">Scene Location & Mood:</div>
                <div class="text-white font-medium mt-0.5 flex items-center gap-1.5">
                  <span class="w-1.5 h-1.5 rounded-full bg-emerald-400"></span>
                  <span>{{ coreMemory.current_scene_location }} • {{ coreMemory.current_mood }}</span>
                </div>
              </div>

              <div class="space-y-1.5 pt-1 border-t border-[#26282e]">
                <div class="text-[10px] text-gray-400 uppercase font-semibold">Live Dynamic Attire</div>
                <div class="text-[11px] text-pink-200">
                  <span class="font-semibold text-pink-400">{{ activeCharacter.name }}:</span>
                  {{ coreMemory.character_attire || activeCharacter.clothing || 'Baseline attire' }}
                </div>
                <div v-if="coreMemory.garment_slots && coreMemory.garment_slots.length > 0" class="flex flex-wrap gap-1 mt-1">
                  <span
                    v-for="slot in coreMemory.garment_slots"
                    :key="slot.slot_id"
                    class="px-1.5 py-0.5 rounded text-[10px] font-mono border"
                    :class="{
                      'bg-emerald-950/40 text-emerald-300 border-emerald-800/40': slot.status === 'Worn',
                      'bg-amber-950/40 text-amber-300 border-amber-800/40': slot.status === 'Displaced',
                      'bg-orange-950/40 text-orange-300 border-orange-800/40': slot.status === 'Damaged',
                      'bg-rose-950/40 text-rose-400 border-rose-800/40 line-through opacity-70': slot.status === 'Removed',
                    }"
                    :title="slot.status + (slot.sensory_clause ? ': ' + slot.sensory_clause : '')"
                  >
                    {{ slot.canonical_name }}
                  </span>
                </div>
                <div class="text-[11px] text-blue-200">
                  <span class="font-semibold text-blue-400">{{ activePersona ? activePersona.name : 'You' }}:</span>
                  {{ coreMemory.user_attire || (activePersona ? activePersona.default_clothing.join(', ') : 'Casual clothes') }}
                </div>
              </div>

              <div v-if="coreMemory.hidden_character_goal">
                <div class="text-[10px] text-gray-400">Hidden Drive / Goal:</div>
                <div class="text-gray-300 italic text-[11px] mt-0.5">{{ coreMemory.hidden_character_goal }}</div>
              </div>
            </div>

            <!-- Session Actions -->
            <div class="bg-[#1a1b1e] p-2.5 rounded-xl border border-[#2c2e33] space-y-1.5">
              <div class="text-[10px] tracking-wider text-gray-400 uppercase font-semibold px-1 mb-1">Session Actions</div>
              <button
                type="button"
                @click="showSessionsDrawer = true; fetchCharacterSessions()"
                class="w-full py-2 px-3 bg-[#202126] hover:bg-[#27282e] text-gray-200 rounded-lg text-xs font-medium flex items-center justify-between"
              >
                <span class="flex items-center gap-2">
                  <History class="w-3.5 h-3.5 text-pink-400" />
                  <span>All Chats</span>
                </span>
                <span class="text-[10px] px-1.5 py-0.5 rounded bg-[#16171a] text-pink-300 font-mono font-medium">{{ characterSessions.length }}</span>
              </button>
              <button
                type="button"
                @click="startNewChat"
                class="w-full py-2 px-3 bg-[#202126] hover:bg-[#27282e] text-gray-200 rounded-lg text-xs font-medium flex items-center gap-2"
              >
                <Plus class="w-3.5 h-3.5 text-pink-400" />
                <span>New Chat Session</span>
              </button>
              <div class="flex gap-1.5">
                <button
                  type="button"
                  @click="exportChat('txt')"
                  class="flex-1 py-1.5 px-2 bg-[#202126] hover:bg-[#27282e] text-gray-300 rounded-lg text-[11px] font-medium flex items-center justify-center gap-1.5"
                >
                  <FileText class="w-3.5 h-3.5 text-blue-400" /> Export TXT
                </button>
                <button
                  type="button"
                  @click="exportChat('json')"
                  class="flex-1 py-1.5 px-2 bg-[#202126] hover:bg-[#27282e] text-gray-300 rounded-lg text-[11px] font-medium flex items-center justify-center gap-1.5"
                >
                  <Download class="w-3.5 h-3.5 text-purple-400" /> Export JSON
                </button>
              </div>
            </div>
          </div>
        </aside>

        <!-- Main Chat Column -->
        <main class="flex-1 flex flex-col justify-between relative overflow-hidden transition-colors" :style="{ backgroundColor: currentTheme.bgMain }">
          <!-- Chat Sub-Header -->
          <header
            v-show="!isZenMode"
            class="h-14 border-b px-3 sm:px-6 flex items-center justify-between select-none z-10 transition-colors gap-2 overflow-x-auto no-scrollbar flex-shrink-0"
            :style="{ backgroundColor: currentTheme.bgSidebar, borderColor: currentTheme.borderColor }"
          >
            <div class="flex items-center gap-2 flex-shrink-0">
              <button
                type="button"
                @click="showChatSidebar = !showChatSidebar"
                class="p-1.5 rounded-xl bg-[#1f2025] hover:bg-[#27282f] border border-[#2c3038] text-gray-300 hover:text-white transition-all shadow-sm"
                :title="showChatSidebar ? 'Hide Character Sidebar' : 'Show Character Sidebar'"
              >
                <PanelLeftClose v-if="showChatSidebar" class="w-4 h-4 text-pink-400" />
                <PanelLeft v-else class="w-4 h-4 text-pink-400" />
              </button>

              <button
                type="button"
                @click="currentView = 'home'"
                class="flex items-center gap-1.5 px-2.5 sm:px-3 py-1.5 rounded-xl bg-[#1f2025] hover:bg-[#27282f] border border-[#2c3038] text-xs font-semibold text-gray-200 hover:text-white transition-all shadow-sm"
              >
                <Compass class="w-3.5 h-3.5 text-pink-400" />
                <span class="hidden sm:inline">Explore Bots</span>
              </button>

              <button
                type="button"
                @click="openCharacterPage(activeCharacterAsSummary)"
                class="flex items-center gap-1.5 px-2.5 sm:px-3 py-1.5 rounded-xl bg-[#1f2025] hover:bg-[#27282f] border border-[#2c3038] text-xs font-semibold text-gray-200 hover:text-white transition-all shadow-sm"
              >
                <BookOpen class="w-3.5 h-3.5 text-pink-400" />
                <span class="truncate max-w-[110px] sm:max-w-[150px]">{{ activeCharacter.name }} Card</span>
              </button>
            </div>

            <div class="flex items-center gap-1.5 sm:gap-2 flex-shrink-0">
              <button
                type="button"
                @click="showPersonaModal = true"
                class="flex items-center gap-1.5 px-2.5 sm:px-3 py-1.5 rounded-lg bg-[#1f2025] hover:bg-[#27282f] border border-[#2c3038] text-xs font-semibold text-gray-200 hover:text-white transition-all"
              >
                <User class="w-3 h-3 text-pink-400" />
                <span class="truncate max-w-[70px] sm:max-w-[100px]">{{ activePersona ? activePersona.name : 'Persona' }}</span>
                <ChevronDown class="w-3 h-3 text-gray-400" />
              </button>

              <button
                type="button"
                @click="showInspectorDrawer = !showInspectorDrawer; if (showInspectorDrawer) refreshActiveLoreHits()"
                class="flex items-center gap-1.5 px-2.5 sm:px-3 py-1.5 rounded-lg border text-xs font-semibold transition-all shadow-sm"
                :class="
                  showInspectorDrawer
                    ? 'bg-pink-600/20 border-pink-500/50 text-pink-300'
                    : 'bg-[#1f2025] hover:bg-[#27282f] border-[#2c3038] text-gray-300 hover:text-white'
                "
              >
                <Search class="w-3.5 h-3.5 text-pink-400" />
                <span class="hidden lg:inline">Inspector</span>
              </button>

              <button
                type="button"
                @click="showSessionsDrawer = true; fetchCharacterSessions()"
                class="flex items-center gap-1.5 px-2.5 sm:px-3 py-1.5 rounded-lg bg-[#1f2025] hover:bg-[#27282f] border border-[#2c3038] text-xs font-semibold text-gray-200 hover:text-white transition-all"
              >
                <History class="w-3.5 h-3.5 text-pink-400" />
                <span class="hidden sm:inline">Chats</span> ({{ characterSessions.length }})
              </button>

              <button
                type="button"
                @click="startNewChat"
                class="flex items-center gap-1.5 px-2.5 sm:px-3 py-1.5 rounded-lg bg-pink-600/15 hover:bg-pink-600/25 border border-pink-500/40 text-xs font-semibold text-pink-300 hover:text-white transition-all"
              >
                <Plus class="w-3.5 h-3.5 text-pink-400" />
                <span class="hidden sm:inline">New Chat</span>
              </button>

              <button
                type="button"
                @click="openCharacterSheetModal(false)"
                class="flex items-center gap-1.5 px-2.5 sm:px-3 py-1.5 rounded-lg bg-[#1f2025] hover:bg-[#27282f] border border-[#2c3038] text-xs font-semibold text-gray-200 hover:text-white transition-all"
              >
                <Sparkles class="w-3.5 h-3.5 text-amber-400" />
                <span>Attire</span>
              </button>

              <button
                type="button"
                @click="isStreamingEnabled = !isStreamingEnabled"
                class="flex items-center gap-1.5 px-2.5 sm:px-3 py-1.5 rounded-lg border text-xs font-semibold transition-all"
                :class="
                  isStreamingEnabled
                    ? 'bg-pink-600/15 border-pink-500/40 text-pink-300'
                    : 'bg-[#1a1b1e] border-[#2c3038] text-gray-400 hover:text-gray-200'
                "
              >
                <Zap class="w-3.5 h-3.5" :class="isStreamingEnabled ? 'text-pink-400' : 'text-gray-500'" />
                <span class="hidden sm:inline">Stream:</span> <span>{{ isStreamingEnabled ? 'ON' : 'OFF' }}</span>
              </button>

              <button
                type="button"
                @click="isZenMode = !isZenMode"
                class="flex items-center gap-1.5 px-2.5 sm:px-3 py-1.5 rounded-lg border text-xs font-medium transition-all"
                :class="
                  isZenMode
                    ? 'bg-pink-600 text-white border-pink-400'
                    : 'bg-[#1f2025] hover:bg-[#27282f] border-[#2c3038] text-gray-300 hover:text-white'
                "
                title="Toggle Zen Mode (Ctrl+J)"
              >
                <Glasses class="w-3.5 h-3.5 text-pink-400" />
                <span class="hidden sm:inline">Zen</span>
              </button>
            </div>
          </header>

          <!-- Non-intrusive Offline LLM Diagnostic Banner -->
          <div
            v-if="!runnerIsOnline && !offlineBannerDismissed && !isZenMode"
            class="px-4 py-2 bg-amber-950/35 border-b border-amber-500/30 flex items-center justify-between gap-3 text-xs flex-shrink-0"
          >
            <div class="flex items-center gap-2 text-amber-200 min-w-0">
              <WifiOff class="w-3.5 h-3.5 text-amber-400 flex-shrink-0" />
              <span class="truncate">
                Local LLM runner offline at <code class="font-mono text-amber-300">{{ runnerStatus.base_url }}</code>.
                Start LM Studio or Ollama to generate replies.
              </span>
            </div>
            <div class="flex items-center gap-2 flex-shrink-0">
              <button
                type="button"
                @click="refreshRunnerStatus"
                :disabled="isScanningModels"
                class="px-2.5 py-1 rounded-lg bg-amber-500/20 hover:bg-amber-500/30 text-amber-200 border border-amber-500/40 text-[11px] font-semibold flex items-center gap-1"
              >
                <RefreshCw class="w-3 h-3" :class="{ 'animate-spin': isScanningModels }" />
                <span>Retry</span>
              </button>
              <button
                type="button"
                @click="openSettings('generation')"
                class="px-2.5 py-1 rounded-lg bg-[#18191d] hover:bg-[#25272e] text-gray-200 border border-[#30333d] text-[11px] font-semibold"
              >
                Settings
              </button>
              <button
                type="button"
                @click="offlineBannerDismissed = true"
                class="text-amber-300/70 hover:text-white px-1"
                aria-label="Dismiss offline notice"
              >
                &times;
              </button>
            </div>
          </div>

          <!-- Message History Stream -->
          <div
            ref="chatScrollContainer"
            @scroll="onChatScroll"
            class="flex-1 overflow-y-auto px-4 sm:px-6 pt-6 pb-32 space-y-5 select-text custom-scrollbar transition-colors"
            :style="{ backgroundColor: currentTheme.bgMain }"
          >
            <div class="max-w-3xl mx-auto w-full space-y-5">
              <ChatMessageItem
                v-for="(msg, index) in messages"
                :key="msg.id"
                :msg="msg"
                :index="index"
                :isStreaming="isStreaming"
                :characterName="activeCharacter.name"
                :characterAvatar="getCardAvatar(activeCharacter)"
                :userName="activePersona ? activePersona.name : userProfile.name"
                :userAvatar="activePersona?.avatar_path || userProfile.avatar"
                :currentTheme="currentTheme"
                :fontSizePx="fontSizePx"
                :lineHeightMultiplier="lineHeightMultiplier"
                :paragraphSpacingClass="paragraphSpacingClass"
                :activeFontFamilyStack="activeFontFamilyStack"
                :resolvedDialogueColor="resolvedDialogueColor"
                :resolvedActionColor="resolvedActionColor"
                @prev-swipe="prevSwipe"
                @next-swipe="nextSwipe"
                @regenerate="regenerateAssistantTurn"
                @continue-turn="continueAssistantTurn"
                @branch="branchFromMessage"
                @delete="deleteMessage"
                @copy="copyToClipboard"
                @start-edit="startEditing"
                @save-edit="saveEdit"
                @cancel-edit="cancelEdit"
                @copy-error="copyDiagnosticReport"
                @open-settings="openSettings('generation')"
              />

              <!-- Live Streaming Bubble -->
              <div v-if="isStreaming" class="flex flex-col items-start ui-fade-in">
                <div class="text-[11px] text-gray-400 mb-1.5 px-1 font-semibold flex items-center justify-between w-full max-w-3xl select-none">
                  <div class="flex items-center gap-2">
                    <span class="text-pink-300">{{ activeCharacter.name }}</span>
                    <span class="text-gray-500 font-normal">
                      ({{ isContinuing ? 'continuing narrative...' : 'generating...' }})
                    </span>
                    <span
                      v-if="liveTokensPerSec > 0"
                      class="px-2 py-0.5 rounded-full bg-emerald-500/15 border border-emerald-500/30 text-emerald-300 font-mono text-[10px]"
                    >
                      {{ liveTokensPerSec.toFixed(1) }} tok/s
                    </span>
                  </div>
                  <button
                    type="button"
                    @click="stopGeneration"
                    class="px-2.5 py-0.5 rounded-lg bg-red-950/50 hover:bg-red-900/70 border border-red-500/50 text-red-300 hover:text-white text-[11px] font-semibold flex items-center gap-1.5 transition-all"
                  >
                    <Square class="w-3 h-3 fill-current text-red-400" />
                    <span>Stop</span>
                  </button>
                </div>

                <div
                  v-if="isStreamingEnabled"
                  class="w-full max-w-3xl rounded-2xl p-4 border rounded-tl-sm shadow-lg transition-all"
                  :style="{ backgroundColor: currentTheme.botBubbleBg, borderColor: currentTheme.botBubbleBorder }"
                >
                  <div v-if="streamThought" class="mb-3 border-b border-[#2c2e33] pb-2 text-[11px] font-mono text-purple-400">
                    <div class="flex items-center gap-1.5 mb-1 select-none">
                      <Brain class="w-3.5 h-3.5 animate-pulse" />
                      <span>Reasoning Inner Monologue...</span>
                    </div>
                    <div class="p-2.5 bg-[#121316] rounded-xl text-gray-300 whitespace-pre-wrap select-text leading-relaxed">
                      {{ streamThought }}
                    </div>
                  </div>

                  <div v-if="!streamDialogue && !streamThought" class="text-xs text-gray-400 italic flex items-center gap-2">
                    <span class="inline-block w-2 h-3.5 animate-pulse" :style="{ backgroundColor: currentTheme.accentColor }"></span>
                    <span>{{ activeCharacter.name }} is thinking...</span>
                  </div>

                  <ProseRenderer
                    v-if="streamDialogue"
                    :text="streamDialogue"
                    :isStreaming="true"
                    :dialogueColor="resolvedDialogueColor"
                    :actionColor="resolvedActionColor"
                    :textMain="currentTheme.textMain"
                    :paragraphSpacingClass="paragraphSpacingClass"
                    :fontSizePx="fontSizePx"
                    :lineHeight="lineHeightMultiplier"
                    :fontFamily="activeFontFamilyStack"
                  />
                </div>

                <div
                  v-else
                  class="max-w-md rounded-2xl p-3.5 border bg-[#18191d] text-gray-200 border-pink-500/20 rounded-tl-sm shadow-lg flex items-center gap-3"
                >
                  <div class="w-8 h-8 rounded-full overflow-hidden bg-pink-950/40 border border-pink-500/30 flex-shrink-0 flex items-center justify-center">
                    <img v-if="getCardAvatar(activeCharacter)" :src="getCardAvatar(activeCharacter)" class="w-full h-full object-cover" />
                    <User v-else class="w-4 h-4 text-pink-400" />
                  </div>
                  <div class="space-y-1">
                    <div class="text-xs text-gray-200 font-medium">
                      {{ isContinuing ? 'Continuing story...' : `${activeCharacter.name} is writing...` }}
                    </div>
                    <div class="text-[11px] text-gray-400 font-mono">Streaming disabled in settings</div>
                  </div>
                </div>
              </div>
            </div>
          </div>

          <!-- Floating Composer Dock -->
          <footer class="pointer-events-none absolute bottom-0 inset-x-0 z-30 px-3 sm:px-6 pb-5 pt-0 select-none">
            <div class="max-w-3xl mx-auto w-full relative">
              <!-- Jump to Latest Pill (Visible when user scrolls up) -->
              <div v-if="userScrolledUp" class="pointer-events-auto flex justify-center mb-2">
                <button
                  type="button"
                  @click="scrollToBottom(true)"
                  class="px-3.5 py-1.5 rounded-full bg-zinc-900/90 hover:bg-zinc-800 backdrop-blur-xl border border-white/15 text-xs font-semibold text-zinc-200 hover:text-white shadow-xl flex items-center gap-1.5 transition-all"
                >
                  <ArrowDown class="w-3.5 h-3.5 text-pink-400" />
                  <span>{{ isStreaming ? 'Resume Live Scroll' : 'Jump to Latest' }}</span>
                </button>
              </div>

              <!-- Quick Actions Popover -->
              <div
                v-if="showActionsMenu"
                class="pointer-events-auto mb-2 rounded-2xl bg-zinc-950/90 backdrop-blur-2xl border border-white/15 shadow-[0_20px_50px_rgba(0,0,0,0.85)] p-3 space-y-3 ui-fade-in"
              >
                <div class="flex flex-wrap items-center gap-2 text-xs font-medium">
                  <button
                    type="button"
                    @click="insertActionCue('*', '*'); showActionsMenu = false"
                    class="px-3 py-1.5 rounded-xl bg-white/[0.06] hover:bg-white/[0.12] text-zinc-200 border border-white/10 flex items-center gap-1.5"
                  >
                    <Sparkles class="w-3.5 h-3.5 text-violet-400" />
                    <span>*Action*</span>
                  </button>
                  <button
                    type="button"
                    @click="insertActionCue('*[Scene Change: ', ']* '); showActionsMenu = false"
                    class="px-3 py-1.5 rounded-xl bg-white/[0.06] hover:bg-white/[0.12] text-zinc-200 border border-white/10 flex items-center gap-1.5"
                  >
                    <Compass class="w-3.5 h-3.5 text-purple-400" />
                    <span>/scene</span>
                  </button>
                  <button
                    type="button"
                    @click="insertActionCue('(OOC: ', ') '); showActionsMenu = false"
                    class="px-3 py-1.5 rounded-xl bg-white/[0.06] hover:bg-white/[0.12] text-zinc-200 border border-white/10 flex items-center gap-1.5"
                  >
                    <Terminal class="w-3.5 h-3.5 text-amber-400" />
                    <span>(OOC:)</span>
                  </button>
                  <button
                    v-if="lastMessageIsAssistant && !isStreaming"
                    type="button"
                    @click="continueAssistantTurn(); showActionsMenu = false"
                    class="px-3 py-1.5 rounded-xl bg-emerald-950/40 hover:bg-emerald-900/60 text-emerald-300 border border-emerald-500/40 flex items-center gap-1.5"
                  >
                    <FastForward class="w-3.5 h-3.5 text-emerald-400" />
                    <span>Continue</span>
                  </button>
                  <button
                    v-if="lastMessageIsAssistant && !isStreaming"
                    type="button"
                    @click="regenerateAssistantTurn(messages.length - 1); showActionsMenu = false"
                    class="px-3 py-1.5 rounded-xl bg-sky-950/40 hover:bg-sky-900/60 text-sky-300 border border-sky-500/40 flex items-center gap-1.5"
                  >
                    <RotateCcw class="w-3.5 h-3.5 text-sky-400" />
                    <span>Swipe / Retry</span>
                  </button>
                </div>

                <div class="flex items-center justify-between text-[11px] text-zinc-400 border-t border-white/10 pt-2 font-mono">
                  <div class="flex items-center gap-2">
                    <span>{{ userInput.length }} chars</span>
                    <span>&bull;</span>
                    <span class="text-violet-300">~{{ Math.ceil(userInput.length / 3.8) }} tok</span>
                  </div>
                  <div class="flex items-center gap-3">
                    <button
                      type="button"
                      @click="autoScroll = !autoScroll"
                      class="flex items-center gap-1 text-[11px]"
                      :class="autoScroll ? 'text-violet-300 font-semibold' : 'text-zinc-500'"
                    >
                      <ArrowDown class="w-3 h-3" />
                      <span>Auto-Scroll: {{ autoScroll ? 'ON' : 'OFF' }}</span>
                    </button>
                  </div>
                </div>
              </div>

              <!-- Composer Capsule -->
              <div class="pointer-events-auto rounded-2xl bg-zinc-900/55 hover:bg-zinc-900/70 focus-within:bg-zinc-900/85 backdrop-blur-2xl border border-white/10 focus-within:border-white/25 shadow-[0_12px_40px_rgba(0,0,0,0.65)] p-1.5 sm:p-2 flex items-end gap-2 transition-all">
                <button
                  type="button"
                  @click="showActionsMenu = !showActionsMenu"
                  aria-label="Open Actions Menu"
                  class="h-10 w-10 rounded-xl bg-white/[0.05] hover:bg-white/[0.12] text-zinc-300 hover:text-white flex items-center justify-center transition-all flex-shrink-0 border border-white/10"
                >
                  <Plus class="w-4 h-4 transition-transform duration-200" :class="{ 'rotate-45': showActionsMenu }" />
                </button>

                <div class="flex-1 min-w-0 py-0.5">
                  <textarea
                    ref="composerTextareaRef"
                    v-model="userInput"
                    @input="resizeComposer"
                    @keydown.enter.exact.prevent="sendMessage"
                    rows="1"
                    :placeholder="`Write as ${activePersona ? activePersona.name : userProfile.name}... (Enter to send, Shift+Enter for newline)`"
                    class="w-full bg-transparent text-sm text-zinc-100 placeholder-zinc-500 outline-none resize-none leading-relaxed px-1.5 min-h-[36px] max-h-40 select-text custom-scrollbar"
                  ></textarea>
                </div>

                <button
                  v-if="isStreaming"
                  type="button"
                  @click="stopGeneration"
                  aria-label="Stop Generation"
                  class="h-10 w-10 rounded-xl bg-rose-600/90 hover:bg-rose-500 text-white flex items-center justify-center transition-all shadow-lg flex-shrink-0"
                  title="Stop Generation (Esc)"
                >
                  <Square class="w-4 h-4 fill-current" />
                </button>
                <button
                  v-else
                  type="button"
                  @click="sendMessage"
                  :disabled="!userInput.trim()"
                  aria-label="Send Message"
                  class="h-10 w-10 rounded-xl disabled:opacity-30 text-white flex items-center justify-center transition-all shadow-lg flex-shrink-0 hover:scale-105 active:scale-95"
                  :style="{ backgroundColor: currentTheme.accentColor || '#ec4899' }"
                  title="Send Message (Enter)"
                >
                  <Send class="w-4 h-4" />
                </button>
              </div>
            </div>
          </footer>
        </main>

        <!-- Right Tactical Inspector Drawer -->
        <TacticalInspectorDrawer
          :show="showInspectorDrawer && !isZenMode"
          :currentTheme="currentTheme"
          :activeCharacter="activeCharacter"
          :activeCharacterAvatar="getCardAvatar(activeCharacter)"
          :activeCharacterTags="savedCharacters.find((c) => c.id === activeCharacterId)?.tags || []"
          :activePersona="activePersona"
          :userName="userProfile.name"
          :coreMemory="coreMemory"
          :trustTierLabel="trustTier.label"
          :messageCount="messages.length"
          :attachedLorebooks="attachedCharacterLorebooks"
          :activeLoreHits="activeLoreHits"
          :lastTokenUsage="lastTokenUsage"
          :contextLimit="contextLimit"
          @close="showInspectorDrawer = false"
          @open-lorebooks="openLorebookManagerModal()"
          @refresh-lore-hits="refreshActiveLoreHits"
        />
      </div>
    </div>

    <!-- HOVER QUICK-PREVIEW POPOVER -->
    <div
      v-if="hoveredCard && currentView === 'home'"
      class="fixed z-40 w-[360px] rounded-2xl bg-[#16171c]/95 backdrop-blur-xl border border-pink-500/40 shadow-2xl p-4 space-y-2.5 pointer-events-none ui-fade-in"
      :style="{ left: `${hoverPos.x}px`, top: `${hoverPos.y}px` }"
    >
      <div class="flex items-center gap-3">
        <img v-if="getCardAvatar(hoveredCard)" :src="getCardAvatar(hoveredCard)" class="w-12 h-12 rounded-xl object-cover border border-pink-500/30" />
        <div class="min-w-0">
          <div class="text-sm font-bold text-white truncate">{{ hoveredCard.name }}</div>
          <div v-if="hoveredCard.creator" class="text-[11px] font-mono text-pink-300">@{{ hoveredCard.creator }}</div>
        </div>
      </div>
      <p class="text-xs text-gray-300 line-clamp-3 leading-relaxed">{{ hoveredCard.description }}</p>
      <div class="p-2.5 rounded-xl bg-[#111216] border border-[#26282e] text-[11px] text-gray-400 italic line-clamp-3">
        {{ hoveredCard.first_mes }}
      </div>
    </div>

    <!-- MODALS -->
    <PersonaManagerModal
      :show="showPersonaModal"
      :personas="userPersonas"
      :activePersona="activePersona"
      :editingPersona="editingPersona"
      :activeCharacterId="activeCharacterId"
      :activeCharacterName="activeCharacter.name"
      :bindToActiveChar="bindToActiveChar"
      @close="showPersonaModal = false"
      @open-create="openCreatePersonaModal"
      @open-edit="openEditPersonaModal"
      @select-persona="selectPersona"
      @save-persona="savePersona"
      @delete-persona="deletePersona"
      @update:bindToActiveChar="bindToActiveChar = $event"
    />

    <LettaQuickEditModal
      :show="showLettaQuickEdit"
      :characterName="activeCharacter.name"
      :personaName="activePersona ? activePersona.name : 'User'"
      :initialMood="coreMemory.current_mood"
      :initialLocation="coreMemory.current_scene_location"
      :initialCharAttire="coreMemory.character_attire || ''"
      :initialUserAttire="coreMemory.user_attire || ''"
      @close="showLettaQuickEdit = false"
      @apply="applyLettaQuickEdit"
    />

    <CharacterSheetModal
      :show="showCharacterSheetModal"
      :sheet="editingCharacterSheet"
      :avatarUrl="getEditingSheetAvatar()"
      :activeCharacterId="activeCharacterId"
      :activeCoreAttire="coreMemory.character_attire"
      :isSaving="isSavingCharacterSheet"
      :visualModel="currentVisualModel"
      :activeModelId="runnerStatus.model_name"
      :availableModels="runnerStatus.available_models"
      @close="showCharacterSheetModal = false"
      @save="saveCharacterSheet"
      @delete="deleteActiveCharacterFromSheet"
      @update:visualModel="currentVisualModel = $event"
      @visual-saved="onVisualModelSaved"
    />

    <CharacterLibraryModal
      :show="showCharacterLibrary"
      :characters="savedCharacters"
      :activeCharacterId="activeCharacterId"
      :activeCharacterName="activeCharacter.name"
      :isLoading="isLoadingCharacters"
      @close="showCharacterLibrary = false"
      @open-import="showCharacterLibrary = false; showImportModal = true"
      @select-character="selectSavedCharacter"
      @delete-character="deleteSavedCharacter"
      @edit-sheet="openCharacterSheetModal"
    />

    <SessionsDrawerModal
      :show="showSessionsDrawer"
      :characterName="activeCharacter.name"
      :sessions="characterSessions"
      :activeSessionId="activeSessionId"
      @close="showSessionsDrawer = false"
      @new-chat="startNewChat"
      @switch-session="switchChatSession"
      @rename-session="handleRenameSession"
      @delete-session="handleDeleteSession"
      @export-chat="exportChat"
    />

    <ImportModal
      :show="showImportModal"
      :isImporting="isImporting"
      :clipboardAutoImporting="clipboardAutoImporting"
      :importError="importError"
      :cardUrlInput="cardUrlInput"
      :jsonInputText="jsonInputText"
      @close="showImportModal = false"
      @update:cardUrlInput="cardUrlInput = $event"
      @update:jsonInputText="jsonInputText = $event"
      @clear-error="importError = ''"
      @import-url="importCardFromUrl"
      @import-json="importCharacterJson"
      @auto-import-clipboard="autoImportFromClipboard"
      @file-upload="handleFileUpload"
      @drop-file="handleFileDrop"
      @copy-error="copyImportErrorReport"
    />

    <LogsModal
      :show="showLogsModal"
      :logs="systemLogs"
      @close="showLogsModal = false"
      @clear="systemLogs = []"
    />

    <SettingsModal
      :show="showSettingsModal"
      :initialTab="settingsInitialTab"
      :runnerStatus="runnerStatus"
      :isScanningModels="isScanningModels"
      :customModelInput="customModelInput"
      :temperature="temperature"
      :maxTokens="maxTokens"
      :contextLimit="contextLimit"
      :topP="topP"
      :repetitionPenalty="repetitionPenalty"
      :apiToken="apiToken"
      :isStreamingEnabled="isStreamingEnabled"
      :customSystemPrompt="customSystemPrompt"
      :postHistoryInstructions="postHistoryInstructions"
      :userProfile="userProfile"
      :fontSizePx="fontSizePx"
      :activeTheme="activeTheme"
      :fontFamily="fontFamily"
      :lineSpacing="lineSpacing"
      :paragraphSpacing="paragraphSpacing"
      :actionStyle="actionStyle"
      :dialogueStyle="dialogueStyle"
      :currentTheme="currentTheme"
      :lineHeightMultiplier="lineHeightMultiplier"
      :paragraphSpacingClass="paragraphSpacingClass"
      :activeFontFamilyStack="activeFontFamilyStack"
      :resolvedDialogueColor="resolvedDialogueColor"
      :resolvedActionColor="resolvedActionColor"
      :activeCharacterName="activeCharacter.name"
      @close="showSettingsModal = false"
      @update:customModelInput="customModelInput = $event"
      @update:temperature="temperature = $event"
      @update:maxTokens="maxTokens = $event"
      @update:contextLimit="contextLimit = $event"
      @update:topP="topP = $event"
      @update:repetitionPenalty="repetitionPenalty = $event"
      @update:apiToken="apiToken = $event"
      @update:isStreamingEnabled="isStreamingEnabled = $event"
      @update:customSystemPrompt="customSystemPrompt = $event"
      @update:postHistoryInstructions="postHistoryInstructions = $event"
      @update:userName="userProfile.name = $event"
      @update:userAvatar="userProfile.avatar = $event"
      @update:userDescription="userProfile.description = $event"
      @update:fontSizePx="fontSizePx = $event"
      @update:activeTheme="activeTheme = $event"
      @update:fontFamily="fontFamily = $event"
      @update:lineSpacing="lineSpacing = $event"
      @update:paragraphSpacing="paragraphSpacing = $event"
      @update:actionStyle="actionStyle = $event"
      @update:dialogueStyle="dialogueStyle = $event"
      @update:baseUrl="runnerStatus.base_url = $event"
      @refresh-runner="refreshRunnerStatus"
      @select-model="selectModel"
      @apply-custom-model="selectModel(customModelInput)"
      @update-runner-config="updateRunnerConfig"
      @apply-preset="applyGenerationPreset"
      @reset-defaults="resetSettingsToDefaults(); addLog('info', 'Settings', 'Reset settings to defaults.')"
    />

    <LorebookManagerModal
      :show="showLorebookModal"
      :allLorebooks="allLorebooks"
      :selectedLorebook="selectedLorebook"
      :lorebookEntries="lorebookEntries"
      :editingEntry="editingEntry"
      :isEditingNewEntry="isEditingNewEntry"
      :lorebookTestText="lorebookTestText"
      :simulatedActivatedLore="simulatedActivatedLore"
      :isTestingLorebook="isTestingLorebook"
      @close="showLorebookModal = false"
      @create-lorebook="createNewLorebook"
      @select-lorebook="selectLorebook"
      @save-lorebook="saveSelectedLorebook"
      @delete-lorebook="deleteSelectedLorebook"
      @import-json="importLorebookJsonFile"
      @start-create-entry="startCreateEntry"
      @edit-entry="editExistingEntry"
      @save-entry="saveCurrentEntry"
      @delete-entry="deleteCurrentEntry"
      @update:lorebookTestText="lorebookTestText = $event"
      @test-triggers="testTriggersLive"
    />

    <CommandPalette
      :show="showCommandPalette"
      :items="commandPaletteItems"
      :query="commandQuery"
      @close="showCommandPalette = false"
      @update:query="commandQuery = $event"
      @execute="(item) => item.action()"
    />

    <ConfirmModal
      :show="confirmModal.show"
      :title="confirmModal.title"
      :message="confirmModal.message"
      :confirmText="confirmModal.confirmText"
      :confirmClass="confirmModal.confirmClass"
      :mode="confirmModal.mode"
      :initialValue="confirmModal.initialValue"
      :placeholder="confirmModal.placeholder"
      @cancel="confirmModal.show = false"
      @confirm="executeConfirm"
    />
  </div>
</template>
