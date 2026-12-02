import { ref, computed, watch } from 'vue';
import type { ThemeDefinition } from '../types/roleplay';

export const APP_THEMES: Record<string, ThemeDefinition> = {
  midnight: {
    id: 'midnight',
    name: 'Midnight Obsidian',
    category: 'Dark Classic',
    desc: 'Deep obsidian charcoal with vibrant magenta glow',
    previewColors: ['#121316', '#ec4899', '#1e293b'],
    bgMain: '#121316',
    bgSidebar: '#16171a',
    bgCard: '#18191d',
    bgInput: '#141517',
    borderColor: '#26282d',
    borderLight: '#353840',
    accentColor: '#ec4899',
    accentHover: '#f43f5e',
    accentRgb: '236, 72, 153',
    textMain: '#e2e8f0',
    textMuted: '#94a3b8',
    userBubbleBg: '#1e293b',
    userBubbleBorder: 'rgba(59, 130, 246, 0.35)',
    botBubbleBg: '#18191d',
    botBubbleBorder: 'rgba(236, 72, 153, 0.3)',
  },
  cyberpunk: {
    id: 'cyberpunk',
    name: 'Cyberpunk 2099',
    category: 'Sci-Fi Neon',
    desc: 'Deep night sci-fi with electric cyan and neon aqua accents',
    previewColors: ['#0a0e14', '#06b6d4', '#112233'],
    bgMain: '#0a0e14',
    bgSidebar: '#0e131b',
    bgCard: '#121924',
    bgInput: '#0c1118',
    borderColor: '#1e2c3d',
    borderLight: '#2a3e56',
    accentColor: '#06b6d4',
    accentHover: '#22d3ee',
    accentRgb: '6, 182, 212',
    textMain: '#e0f2fe',
    textMuted: '#7dd3fc',
    userBubbleBg: '#0f2338',
    userBubbleBorder: 'rgba(6, 182, 212, 0.4)',
    botBubbleBg: '#121924',
    botBubbleBorder: 'rgba(6, 182, 212, 0.3)',
  },
  amethyst: {
    id: 'amethyst',
    name: 'Abyssal Amethyst',
    category: 'Fantasy / Ethereal',
    desc: 'Deep cosmic violet with ethereal royal purple highlights',
    previewColors: ['#0d0b16', '#a855f7', '#24183d'],
    bgMain: '#0d0b16',
    bgSidebar: '#131021',
    bgCard: '#171429',
    bgInput: '#0f0d1a',
    borderColor: '#2a2247',
    borderLight: '#3b3063',
    accentColor: '#a855f7',
    accentHover: '#c084fc',
    accentRgb: '168, 85, 247',
    textMain: '#f3e8ff',
    textMuted: '#c084fc',
    userBubbleBg: '#23153d',
    userBubbleBorder: 'rgba(168, 85, 247, 0.4)',
    botBubbleBg: '#171429',
    botBubbleBorder: 'rgba(168, 85, 247, 0.3)',
  },
  emerald: {
    id: 'emerald',
    name: 'Emerald Nocturne',
    category: 'Forest / Noir',
    desc: 'Velvet evergreen shadow with radiant mint and emerald fire',
    previewColors: ['#09120e', '#10b981', '#132b21'],
    bgMain: '#09120e',
    bgSidebar: '#0d1a14',
    bgCard: '#112119',
    bgInput: '#0b1611',
    borderColor: '#1a3629',
    borderLight: '#274f3c',
    accentColor: '#10b981',
    accentHover: '#34d399',
    accentRgb: '16, 185, 129',
    textMain: '#ecfdf5',
    textMuted: '#6ee7b7',
    userBubbleBg: '#122e23',
    userBubbleBorder: 'rgba(16, 185, 129, 0.4)',
    botBubbleBg: '#112119',
    botBubbleBorder: 'rgba(16, 185, 129, 0.3)',
  },
  crimson: {
    id: 'crimson',
    name: 'Crimson Eclipse',
    category: 'Gothic / Velvet',
    desc: 'Shadowy vampire maroon with blood ruby and crimson glow',
    previewColors: ['#13090b', '#f43f5e', '#2e1218'],
    bgMain: '#13090b',
    bgSidebar: '#1a0c0f',
    bgCard: '#221014',
    bgInput: '#150a0d',
    borderColor: '#381920',
    borderLight: '#52252f',
    accentColor: '#f43f5e',
    accentHover: '#fb7185',
    accentRgb: '244, 63, 94',
    textMain: '#ffe4e6',
    textMuted: '#fda4af',
    userBubbleBg: '#331219',
    userBubbleBorder: 'rgba(244, 63, 94, 0.4)',
    botBubbleBg: '#221014',
    botBubbleBorder: 'rgba(244, 63, 94, 0.3)',
  },
  amber: {
    id: 'amber',
    name: 'Amber Tavern',
    category: 'Warm / Vintage',
    desc: 'Dark espresso mahogany with warm golden candlelight',
    previewColors: ['#120e0a', '#f59e0b', '#2a1e12'],
    bgMain: '#120e0a',
    bgSidebar: '#19140e',
    bgCard: '#211a13',
    bgInput: '#14100c',
    borderColor: '#362a1e',
    borderLight: '#4e3c2b',
    accentColor: '#f59e0b',
    accentHover: '#fbbf24',
    accentRgb: '245, 158, 11',
    textMain: '#fef3c7',
    textMuted: '#fcd34d',
    userBubbleBg: '#2d2013',
    userBubbleBorder: 'rgba(245, 158, 11, 0.4)',
    botBubbleBg: '#211a13',
    botBubbleBorder: 'rgba(245, 158, 11, 0.3)',
  },
  slate: {
    id: 'slate',
    name: 'Slate Minimalist',
    category: 'Modern / Neutral',
    desc: 'Cool slate steel with crisp ice blue highlights and clean borders',
    previewColors: ['#0f172a', '#38bdf8', '#1e293b'],
    bgMain: '#0f172a',
    bgSidebar: '#141e33',
    bgCard: '#1e293b',
    bgInput: '#111a2e',
    borderColor: '#334155',
    borderLight: '#475569',
    accentColor: '#38bdf8',
    accentHover: '#7dd3fc',
    accentRgb: '56, 189, 248',
    textMain: '#f8fafc',
    textMuted: '#94a3b8',
    userBubbleBg: '#1e3a5f',
    userBubbleBorder: 'rgba(56, 189, 248, 0.4)',
    botBubbleBg: '#1e293b',
    botBubbleBorder: 'rgba(56, 189, 248, 0.25)',
  },
  oled: {
    id: 'oled',
    name: 'OLED Pitch Black',
    category: 'High Contrast',
    desc: 'Pure #000000 black for OLED displays with vibrant hot pink',
    previewColors: ['#000000', '#f472b6', '#18181b'],
    bgMain: '#000000',
    bgSidebar: '#070708',
    bgCard: '#0d0d0f',
    bgInput: '#050506',
    borderColor: '#222226',
    borderLight: '#333338',
    accentColor: '#f472b6',
    accentHover: '#f687b3',
    accentRgb: '244, 114, 182',
    textMain: '#ffffff',
    textMuted: '#a1a1aa',
    userBubbleBg: '#141418',
    userBubbleBorder: 'rgba(244, 114, 182, 0.45)',
    botBubbleBg: '#0d0d0f',
    botBubbleBorder: 'rgba(244, 114, 182, 0.3)',
  },
};

export interface GenerationPreset {
  id: string;
  name: string;
  desc: string;
  temperature: number;
  topP: number;
  repetitionPenalty: number;
  maxTokens: number;
}

export const GENERATION_PRESETS: GenerationPreset[] = [
  {
    id: 'balanced',
    name: 'Balanced RP',
    desc: 'Natural dialogue & vivid pacing',
    temperature: 0.85,
    topP: 0.95,
    repetitionPenalty: 1.1,
    maxTokens: 2048,
  },
  {
    id: 'creative',
    name: 'Creative Literary',
    desc: 'Expressive imagery & bold turns',
    temperature: 1.05,
    topP: 0.97,
    repetitionPenalty: 1.12,
    maxTokens: 3072,
  },
  {
    id: 'grounded',
    name: 'Focused & Canon',
    desc: 'Strict adherence to lore & memory',
    temperature: 0.65,
    topP: 0.9,
    repetitionPenalty: 1.08,
    maxTokens: 1536,
  },
  {
    id: 'novel',
    name: 'Novel Longform',
    desc: 'Multi-paragraph descriptive scenes',
    temperature: 0.9,
    topP: 0.95,
    repetitionPenalty: 1.14,
    maxTokens: 4096,
  },
];

export const DEFAULT_SYSTEM_PROMPT =
  'Write in third-person descriptive literature. Describe sensory details, physical micro-actions, and subtle emotional shifts. Wrap physical actions in asterisks (*action*) and spoken dialogue in quotes ("dialogue"). Never speak or act on behalf of the user.';

export const DEFAULT_POST_INSTRUCTIONS =
  '[Style: Descriptive roleplay prose. Stay strictly in character. Show, don\'t tell.]';

export function useThemeSettings(onTokenChanged?: () => void) {
  const customModelInput = ref(localStorage.getItem('ore_model_name') || 'local-model');

  const savedTemp = parseFloat(localStorage.getItem('ore_temperature') || '0.85');
  const temperature = ref(!isNaN(savedTemp) ? savedTemp : 0.85);

  const savedMaxTok = parseInt(localStorage.getItem('ore_max_tokens') || '2048', 10);
  const initialMaxTokens = !isNaN(savedMaxTok) && savedMaxTok >= 64 ? (savedMaxTok === 768 ? 2048 : savedMaxTok) : 2048;
  const maxTokens = ref(initialMaxTokens);

  const savedContext = parseInt(localStorage.getItem('ore_context_limit') || '8192', 10);
  const contextLimit = ref(!isNaN(savedContext) && savedContext >= 1024 ? savedContext : 8192);

  const savedTopP = parseFloat(localStorage.getItem('ore_top_p') || '0.95');
  const topP = ref(!isNaN(savedTopP) ? savedTopP : 0.95);

  const savedRepPenalty = parseFloat(localStorage.getItem('ore_rep_penalty') || '1.1');
  const repetitionPenalty = ref(!isNaN(savedRepPenalty) ? savedRepPenalty : 1.1);

  const apiToken = ref(localStorage.getItem('ore_api_token') || '');
  const isStreamingEnabled = ref(localStorage.getItem('ore_streaming_enabled') !== 'false');
  const autoScroll = ref(localStorage.getItem('ore_auto_scroll') !== 'false');

  const userProfile = ref({
    name: localStorage.getItem('ore_user_name') || 'You',
    description:
      localStorage.getItem('ore_user_desc') ??
      'A traveler stepping into a new story.',
    avatar: localStorage.getItem('ore_user_avatar') || '',
  });

  const customSystemPrompt = ref(localStorage.getItem('ore_system_prompt') ?? DEFAULT_SYSTEM_PROMPT);
  const postHistoryInstructions = ref(
    localStorage.getItem('ore_post_instructions') ?? DEFAULT_POST_INSTRUCTIONS
  );

  const initialPx =
    Number(localStorage.getItem('ore_font_size_px')) ||
    (localStorage.getItem('ore_font_size') === 'sm'
      ? 13
      : localStorage.getItem('ore_font_size') === 'lg'
        ? 16
        : 15);
  const fontSizePx = ref<number>(Math.min(Math.max(initialPx, 12), 26));
  const activeTheme = ref<string>(localStorage.getItem('ore_active_theme') || 'midnight');
  const fontFamily = ref<string>(localStorage.getItem('ore_font_family') || 'sans');
  const lineSpacing = ref<'tight' | 'normal' | 'relaxed' | 'loose'>(
    (localStorage.getItem('ore_line_spacing') as any) || 'relaxed'
  );
  const paragraphSpacing = ref<'compact' | 'normal' | 'relaxed'>(
    (localStorage.getItem('ore_paragraph_spacing') as any) || 'normal'
  );
  const actionStyle = ref<string>(localStorage.getItem('ore_action_style') || 'pink');
  const dialogueStyle = ref<string>(localStorage.getItem('ore_dialogue_style') || 'white');

  const currentTheme = computed<ThemeDefinition>(() => APP_THEMES[activeTheme.value] || APP_THEMES.midnight);

  const themeStyles = computed(() => {
    const t = currentTheme.value;
    return {
      '--bg-main': t.bgMain,
      '--bg-sidebar': t.bgSidebar,
      '--bg-card': t.bgCard,
      '--bg-input': t.bgInput,
      '--border-color': t.borderColor,
      '--border-light': t.borderLight,
      '--accent-color': t.accentColor,
      '--accent-hover': t.accentHover,
      '--accent-rgb': t.accentRgb,
      '--text-main': t.textMain,
      '--text-muted': t.textMuted,
      '--bubble-user-bg': t.userBubbleBg,
      '--bubble-user-border': t.userBubbleBorder,
      '--bubble-bot-bg': t.botBubbleBg,
      '--bubble-bot-border': t.botBubbleBorder,
    };
  });

  watch(
    themeStyles,
    (st) => {
      if (typeof document !== 'undefined') {
        for (const [k, v] of Object.entries(st)) {
          document.documentElement.style.setProperty(k, v);
        }
      }
    },
    { immediate: true }
  );

  const lineHeightMultiplier = computed(() => {
    switch (lineSpacing.value) {
      case 'tight':
        return 1.35;
      case 'normal':
        return 1.55;
      case 'loose':
        return 2.05;
      case 'relaxed':
      default:
        return 1.75;
    }
  });

  const paragraphSpacingClass = computed(() => {
    switch (paragraphSpacing.value) {
      case 'compact':
        return 'space-y-2';
      case 'relaxed':
        return 'space-y-5';
      case 'normal':
      default:
        return 'space-y-3';
    }
  });

  const activeFontFamilyStack = computed(() => {
    switch (fontFamily.value) {
      case 'serif':
        return "'Merriweather', Georgia, Cambria, 'Times New Roman', serif";
      case 'rounded':
        return "'Quicksand', 'Nunito', ui-rounded, 'Segoe UI Rounded', system-ui, sans-serif";
      case 'mono':
        return "'JetBrains Mono', Consolas, 'Fira Code', 'Courier New', monospace";
      case 'dyslexic':
        return "'Lexend', 'Atkinson Hyperlegible', system-ui, sans-serif";
      case 'sans':
      default:
        return "'Inter', -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif";
    }
  });

  const resolvedDialogueColor = computed(() => {
    const accent = currentTheme.value.accentColor || '#ec4899';
    if (dialogueStyle.value === 'warm') return '#fef3c7';
    if (dialogueStyle.value === 'accent' || dialogueStyle.value === 'theme') return accent;
    if (dialogueStyle.value === 'bright') return '#ffffff';
    return '#f8fafc';
  });

  const resolvedActionColor = computed(() => {
    const accent = currentTheme.value.accentColor || '#ec4899';
    switch (actionStyle.value) {
      case 'cyan':
        return '#67e8f9';
      case 'purple':
        return '#d8b4fe';
      case 'emerald':
        return '#6ee7b7';
      case 'amber':
        return '#fcd34d';
      case 'crimson':
        return '#fda4af';
      case 'muted':
        return currentTheme.value.textMuted || '#94a3b8';
      case 'theme':
        return accent;
      case 'pink':
      default:
        return '#f472b6';
    }
  });

  function applyGenerationPreset(preset: GenerationPreset) {
    temperature.value = preset.temperature;
    topP.value = preset.topP;
    repetitionPenalty.value = preset.repetitionPenalty;
    maxTokens.value = preset.maxTokens;
  }

  watch(temperature, (val) => localStorage.setItem('ore_temperature', String(val)));
  watch(maxTokens, (val) => {
    localStorage.setItem('ore_max_tokens', String(val));
    if (val > 2048 && contextLimit.value < 16384) {
      contextLimit.value = 16384;
    }
  });
  watch(contextLimit, (val) => localStorage.setItem('ore_context_limit', String(val)));
  watch(topP, (val) => localStorage.setItem('ore_top_p', String(val)));
  watch(repetitionPenalty, (val) => localStorage.setItem('ore_rep_penalty', String(val)));
  watch(apiToken, (val) => {
    localStorage.setItem('ore_api_token', val);
    onTokenChanged?.();
  });
  watch(isStreamingEnabled, (val) => localStorage.setItem('ore_streaming_enabled', String(val)));
  watch(autoScroll, (val) => localStorage.setItem('ore_auto_scroll', String(val)));
  watch(() => userProfile.value.name, (val) => localStorage.setItem('ore_user_name', val));
  watch(() => userProfile.value.description, (val) => localStorage.setItem('ore_user_desc', val));
  watch(() => userProfile.value.avatar, (val) => localStorage.setItem('ore_user_avatar', val));
  watch(customSystemPrompt, (val) => localStorage.setItem('ore_system_prompt', val));
  watch(postHistoryInstructions, (val) => localStorage.setItem('ore_post_instructions', val));
  watch(fontSizePx, (val) => localStorage.setItem('ore_font_size_px', String(val)));
  watch(activeTheme, (val) => localStorage.setItem('ore_active_theme', val));
  watch(fontFamily, (val) => localStorage.setItem('ore_font_family', val));
  watch(lineSpacing, (val) => localStorage.setItem('ore_line_spacing', val));
  watch(paragraphSpacing, (val) => localStorage.setItem('ore_paragraph_spacing', val));
  watch(actionStyle, (val) => localStorage.setItem('ore_action_style', val));
  watch(dialogueStyle, (val) => localStorage.setItem('ore_dialogue_style', val));

  function resetSettingsToDefaults() {
    temperature.value = 0.85;
    maxTokens.value = 2048;
    contextLimit.value = 8192;
    topP.value = 0.95;
    repetitionPenalty.value = 1.1;
    isStreamingEnabled.value = true;
    autoScroll.value = true;
    customSystemPrompt.value = DEFAULT_SYSTEM_PROMPT;
    postHistoryInstructions.value = DEFAULT_POST_INSTRUCTIONS;
    userProfile.value.name = 'You';
    userProfile.value.description = 'A traveler stepping into a new story.';
    userProfile.value.avatar = '';
    fontSizePx.value = 15;
    activeTheme.value = 'midnight';
    fontFamily.value = 'sans';
    lineSpacing.value = 'relaxed';
    paragraphSpacing.value = 'normal';
    actionStyle.value = 'pink';
    dialogueStyle.value = 'white';
  }

  return {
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
  };
}
