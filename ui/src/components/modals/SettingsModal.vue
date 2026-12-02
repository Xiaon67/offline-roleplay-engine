<script setup lang="ts">
import { ref, computed, watch } from 'vue';
import {
  Sliders,
  X,
  Zap,
  Gauge,
  Cpu,
  RefreshCw,
  Check,
  Server,
  Palette,
  Type,
  AlignLeft,
  Sparkles,
  User,
  RotateCcw,
  WifiOff,
  Wifi,
} from 'lucide-vue-next';
import ProseRenderer from '../chat/ProseRenderer.vue';
import { APP_THEMES, GENERATION_PRESETS, type GenerationPreset } from '../../composables/useThemeSettings';
import type { RunnerStatus, ThemeDefinition } from '../../types/roleplay';

const props = defineProps<{
  show: boolean;
  initialTab?: 'generation' | 'prompt' | 'persona' | 'display';
  runnerStatus: RunnerStatus;
  isScanningModels: boolean;
  customModelInput: string;
  temperature: number;
  maxTokens: number;
  contextLimit: number;
  topP: number;
  repetitionPenalty: number;
  apiToken: string;
  isStreamingEnabled: boolean;
  customSystemPrompt: string;
  postHistoryInstructions: string;
  userProfile: { name: string; description: string; avatar: string };
  fontSizePx: number;
  activeTheme: string;
  fontFamily: string;
  lineSpacing: 'tight' | 'normal' | 'relaxed' | 'loose';
  paragraphSpacing: 'compact' | 'normal' | 'relaxed';
  actionStyle: string;
  dialogueStyle: string;
  currentTheme: ThemeDefinition;
  lineHeightMultiplier: number;
  paragraphSpacingClass: string;
  activeFontFamilyStack: string;
  resolvedDialogueColor: string;
  resolvedActionColor: string;
  activeCharacterName: string;
}>();

const emit = defineEmits<{
  (e: 'close'): void;
  (e: 'update:customModelInput', val: string): void;
  (e: 'update:temperature', val: number): void;
  (e: 'update:maxTokens', val: number): void;
  (e: 'update:contextLimit', val: number): void;
  (e: 'update:topP', val: number): void;
  (e: 'update:repetitionPenalty', val: number): void;
  (e: 'update:apiToken', val: string): void;
  (e: 'update:isStreamingEnabled', val: boolean): void;
  (e: 'update:customSystemPrompt', val: string): void;
  (e: 'update:postHistoryInstructions', val: string): void;
  (e: 'update:userName', val: string): void;
  (e: 'update:userAvatar', val: string): void;
  (e: 'update:userDescription', val: string): void;
  (e: 'update:fontSizePx', val: number): void;
  (e: 'update:activeTheme', val: string): void;
  (e: 'update:fontFamily', val: string): void;
  (e: 'update:lineSpacing', val: 'tight' | 'normal' | 'relaxed' | 'loose'): void;
  (e: 'update:paragraphSpacing', val: 'compact' | 'normal' | 'relaxed'): void;
  (e: 'update:actionStyle', val: string): void;
  (e: 'update:dialogueStyle', val: string): void;
  (e: 'update:baseUrl', val: string): void;
  (e: 'refresh-runner'): void;
  (e: 'select-model', model: string): void;
  (e: 'apply-custom-model'): void;
  (e: 'update-runner-config'): void;
  (e: 'apply-preset', preset: GenerationPreset): void;
  (e: 'reset-defaults'): void;
}>();

const settingsTab = ref<'generation' | 'prompt' | 'persona' | 'display'>(props.initialTab || 'generation');

watch(
  () => props.show,
  (visible) => {
    if (visible && props.initialTab) {
      settingsTab.value = props.initialTab;
    }
  }
);

const samplePreviewText =
  '*She pauses at the threshold of the sunlit chamber, her gaze lingering on you with deliberate patience.*\n\n"You must understand that power requires discretion," *she whispers softly, stepping forward into the shadows.* "Nothing is given without sacrifice."';

const activePresetId = computed(() => {
  const match = GENERATION_PRESETS.find(
    (p) =>
      Math.abs(p.temperature - props.temperature) < 0.01 &&
      Math.abs(p.topP - props.topP) < 0.01 &&
      Math.abs(p.repetitionPenalty - props.repetitionPenalty) < 0.01 &&
      p.maxTokens === props.maxTokens
  );
  return match?.id || null;
});

const runnerIsOnline = computed(() => {
  if (props.runnerStatus.is_online !== undefined) return props.runnerStatus.is_online;
  return (props.runnerStatus.available_models?.length || 0) > 0;
});
</script>

<template>
  <div
    v-if="show"
    @click.self="emit('close')"
    @keydown.esc="emit('close')"
    role="dialog"
    aria-modal="true"
    aria-label="Chat Settings & Local Engine"
    class="fixed inset-0 bg-black/65 backdrop-blur-sm flex items-center justify-center z-50 p-4"
  >
    <div
      class="bg-[#18191d] border border-[#2c2e33] rounded-2xl w-full max-w-2xl p-6 shadow-2xl space-y-4 ui-fade-in flex flex-col max-h-[88vh]"
    >
      <!-- Header -->
      <div class="flex justify-between items-center pb-2 border-b border-[#26282d]">
        <div class="flex items-center gap-2">
          <Sliders class="w-5 h-5 text-pink-400" />
          <h3 class="text-base font-bold text-white">Chat Settings & Local Engine</h3>
        </div>
        <button
          type="button"
          @click="emit('close')"
          aria-label="Close Settings"
          class="text-gray-400 hover:text-white p-1"
        >
          <X class="w-4 h-4" />
        </button>
      </div>

      <!-- Tabs -->
      <div class="flex flex-wrap gap-1.5 border-b border-[#26282d] pb-2 text-xs">
        <button
          type="button"
          @click="settingsTab = 'generation'"
          class="px-3 py-1.5 rounded-lg font-medium transition-all"
          :class="
            settingsTab === 'generation'
              ? 'bg-pink-600/20 text-pink-300 border border-pink-500/40'
              : 'text-gray-400 hover:text-gray-200'
          "
        >
          Generation & API
        </button>
        <button
          type="button"
          @click="settingsTab = 'prompt'"
          class="px-3 py-1.5 rounded-lg font-medium transition-all"
          :class="
            settingsTab === 'prompt'
              ? 'bg-pink-600/20 text-pink-300 border border-pink-500/40'
              : 'text-gray-400 hover:text-gray-200'
          "
        >
          Jailbreak & Prompts
        </button>
        <button
          type="button"
          @click="settingsTab = 'persona'"
          class="px-3 py-1.5 rounded-lg font-medium transition-all"
          :class="
            settingsTab === 'persona'
              ? 'bg-pink-600/20 text-pink-300 border border-pink-500/40'
              : 'text-gray-400 hover:text-gray-200'
          "
        >
          User Persona
        </button>
        <button
          type="button"
          @click="settingsTab = 'display'"
          class="px-3 py-1.5 rounded-lg font-medium transition-all flex items-center gap-1.5"
          :class="
            settingsTab === 'display'
              ? 'bg-pink-600/20 text-pink-300 border border-pink-500/40'
              : 'text-gray-400 hover:text-gray-200'
          "
        >
          <Palette class="w-3.5 h-3.5" />
          <span>Themes & Typography</span>
        </button>
      </div>

      <!-- Body -->
      <div class="flex-1 overflow-y-auto space-y-4 pr-1 text-xs custom-scrollbar">
        <!-- TAB 1: Generation & API -->
        <div v-if="settingsTab === 'generation'" class="space-y-4">
          <!-- Connection Status Banner -->
          <div
            class="p-3.5 rounded-xl border flex items-center justify-between gap-3"
            :class="
              runnerIsOnline
                ? 'bg-emerald-950/25 border-emerald-500/35'
                : 'bg-amber-950/25 border-amber-500/40'
            "
          >
            <div class="flex items-start gap-2.5 min-w-0">
              <Wifi v-if="runnerIsOnline" class="w-4 h-4 text-emerald-400 mt-0.5 flex-shrink-0" />
              <WifiOff v-else class="w-4 h-4 text-amber-400 mt-0.5 flex-shrink-0" />
              <div class="min-w-0">
                <div class="font-semibold text-xs" :class="runnerIsOnline ? 'text-emerald-300' : 'text-amber-200'">
                  {{ runnerIsOnline ? 'Local LLM Server Connected' : 'Local LLM Server Offline / Unreachable' }}
                </div>
                <div class="text-[11px] text-gray-400 truncate mt-0.5">
                  {{
                    runnerStatus.connection_error ||
                    (runnerIsOnline
                      ? `${runnerStatus.base_url} • ${runnerStatus.available_models?.length || 0} model(s) ready`
                      : `No active server detected at ${runnerStatus.base_url}. Start LM Studio or Ollama and click Scan.`)
                  }}
                </div>
              </div>
            </div>
            <button
              type="button"
              @click="emit('refresh-runner')"
              :disabled="isScanningModels"
              class="px-3 py-1.5 rounded-lg bg-[#1f2025] hover:bg-[#282a30] border border-[#31343c] text-[11px] font-semibold text-gray-200 flex items-center gap-1.5 flex-shrink-0"
            >
              <RefreshCw class="w-3 h-3 text-pink-400" :class="{ 'animate-spin': isScanningModels }" />
              <span>{{ isScanningModels ? 'Probing...' : 'Test Connection' }}</span>
            </button>
          </div>

          <!-- Roleplay Generation Presets -->
          <div class="bg-[#141517] p-3.5 rounded-xl border border-[#25262a] space-y-2.5">
            <div class="flex items-center justify-between">
              <span class="text-gray-200 font-semibold flex items-center gap-1.5">
                <Sparkles class="w-3.5 h-3.5 text-pink-400" />
                <span>Quick Roleplay Sampling Presets</span>
              </span>
              <span class="text-[10px] text-gray-500 font-mono">
                {{ activePresetId ? 'Preset Active' : 'Custom Tuning' }}
              </span>
            </div>
            <div class="grid grid-cols-2 sm:grid-cols-4 gap-2">
              <button
                v-for="preset in GENERATION_PRESETS"
                :key="preset.id"
                type="button"
                @click="emit('apply-preset', preset)"
                class="p-2.5 rounded-xl border text-left transition-all"
                :class="
                  activePresetId === preset.id
                    ? 'bg-pink-600/20 border-pink-500 text-white shadow-sm'
                    : 'bg-[#18191d] border-[#2c2e33] text-gray-300 hover:text-white hover:bg-[#202227]'
                "
              >
                <div class="font-bold text-[11px]" :class="activePresetId === preset.id ? 'text-pink-300' : 'text-gray-200'">
                  {{ preset.name }}
                </div>
                <div class="text-[10px] text-gray-400 mt-0.5 leading-tight">{{ preset.desc }}</div>
                <div class="text-[9px] font-mono text-gray-500 mt-1">
                  T {{ preset.temperature }} · {{ preset.maxTokens }}t
                </div>
              </button>
            </div>
          </div>

          <!-- Live Generation Streaming Toggle -->
          <div class="bg-[#141517] p-3.5 rounded-xl border border-[#25262a] space-y-2.5">
            <div class="flex items-center justify-between">
              <div class="flex items-center gap-2.5">
                <div class="p-2 rounded-lg bg-pink-500/10 border border-pink-500/20">
                  <Zap class="w-4 h-4 text-pink-400" :class="isStreamingEnabled ? 'animate-pulse' : ''" />
                </div>
                <div>
                  <span class="text-gray-200 font-semibold block text-xs">Live Text Generation Streaming</span>
                  <span class="text-[11px] text-gray-400">Stream bot response text live token-by-token in real time</span>
                </div>
              </div>
              <label class="relative inline-flex items-center cursor-pointer select-none">
                <input
                  type="checkbox"
                  :checked="isStreamingEnabled"
                  @change="emit('update:isStreamingEnabled', ($event.target as HTMLInputElement).checked)"
                  class="sr-only peer"
                />
                <div
                  class="w-11 h-6 bg-[#252830] peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:border-gray-300 after:border after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-pink-600"
                ></div>
              </label>
            </div>
          </div>

          <!-- Bot Response Length -->
          <div class="bg-[#141517] p-3.5 rounded-xl border border-[#25262a] space-y-3">
            <div class="flex justify-between items-center">
              <div class="flex items-center gap-2.5">
                <div class="p-2 rounded-lg bg-pink-500/10 border border-pink-500/20">
                  <Gauge class="w-4 h-4 text-pink-400" />
                </div>
                <div>
                  <span class="text-gray-200 font-semibold block text-xs">Bot Response Length</span>
                  <span class="text-[11px] text-gray-400">Max tokens generated per character turn</span>
                </div>
              </div>

              <div class="flex items-center gap-1.5 bg-[#1a1b1e] px-2.5 py-1 rounded-lg border border-[#2c3038]">
                <input
                  type="number"
                  :value="maxTokens"
                  @input="emit('update:maxTokens', Number(($event.target as HTMLInputElement).value) || 128)"
                  @change="
                    emit(
                      'update:maxTokens',
                      Math.min(8192, Math.max(128, Number(($event.target as HTMLInputElement).value) || 2048))
                    )
                  "
                  min="128"
                  max="8192"
                  step="64"
                  class="w-16 bg-transparent font-mono text-pink-400 font-bold text-xs text-right outline-none select-text"
                />
                <span class="text-gray-400 font-mono text-[11px]">tokens</span>
              </div>
            </div>

            <input
              type="range"
              min="128"
              max="8192"
              step="64"
              :value="maxTokens"
              @input="emit('update:maxTokens', Number(($event.target as HTMLInputElement).value))"
              class="w-full accent-pink-500 cursor-pointer"
            />

            <div class="flex items-center justify-between text-[11px] text-gray-400 bg-[#0f1012] px-3 py-1.5 rounded-lg border border-[#202126]">
              <span>Estimated Output: <strong class="text-gray-200">~{{ Math.round(maxTokens * 0.75) }} words</strong></span>
              <span class="font-mono text-pink-300/80">
                approx. {{ Math.max(1, Math.round(maxTokens / 180)) }}
                {{ Math.round(maxTokens / 180) === 1 ? 'paragraph' : 'paragraphs' }}
              </span>
            </div>

            <div class="grid grid-cols-5 gap-1.5">
              <button
                v-for="preset in [
                  { label: 'Short', tokens: 512, desc: 'Quick dialogue (512t)' },
                  { label: 'Standard', tokens: 1024, desc: 'Balanced RP (1024t)' },
                  { label: 'Detailed', tokens: 2048, desc: 'Rich multi-para (2048t)' },
                  { label: 'Novel', tokens: 4096, desc: 'Deep scenes (4096t)' },
                  { label: 'Maximum', tokens: 8192, desc: 'Uncapped (8192t)' },
                ]"
                :key="preset.tokens"
                type="button"
                @click="emit('update:maxTokens', preset.tokens)"
                class="py-1.5 px-2 rounded-lg border text-center transition-all flex flex-col items-center justify-center"
                :class="
                  maxTokens === preset.tokens
                    ? 'bg-pink-600/20 border-pink-500 text-pink-300 font-bold shadow-sm'
                    : 'bg-[#18191d] border-[#2c2e33] text-gray-400 hover:text-white hover:bg-[#202227]'
                "
                :title="preset.desc"
              >
                <span class="text-[11px] font-semibold">{{ preset.label }}</span>
                <span class="text-[9px] font-mono opacity-70">{{ preset.tokens }}t</span>
              </button>
            </div>
          </div>

          <!-- Sampling Sliders -->
          <div class="bg-[#141517] p-3.5 rounded-xl border border-[#25262a] space-y-2">
            <div class="flex justify-between items-center">
              <span class="text-gray-200 font-semibold">Temperature (Creativity)</span>
              <span class="font-mono text-pink-400 font-bold">{{ temperature.toFixed(2) }}</span>
            </div>
            <input
              type="range"
              min="0.1"
              max="2.0"
              step="0.05"
              :value="temperature"
              @input="emit('update:temperature', Number(($event.target as HTMLInputElement).value))"
              class="w-full accent-pink-500 cursor-pointer"
            />
            <p class="text-[11px] text-gray-500">0.70 - 0.90 is optimal for consistent character personality and vivid prose.</p>
          </div>

          <div class="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <div class="bg-[#141517] p-3.5 rounded-xl border border-[#25262a] space-y-2">
              <div class="flex justify-between items-center">
                <span class="text-gray-200 font-semibold">Top P</span>
                <span class="font-mono text-pink-400 font-bold">{{ topP.toFixed(2) }}</span>
              </div>
              <input
                type="range"
                min="0.1"
                max="1.0"
                step="0.05"
                :value="topP"
                @input="emit('update:topP', Number(($event.target as HTMLInputElement).value))"
                class="w-full accent-pink-500 cursor-pointer"
              />
            </div>

            <div class="bg-[#141517] p-3.5 rounded-xl border border-[#25262a] space-y-2">
              <div class="flex justify-between items-center">
                <span class="text-gray-200 font-semibold">Repetition Penalty</span>
                <span class="font-mono text-pink-400 font-bold">{{ repetitionPenalty.toFixed(2) }}</span>
              </div>
              <input
                type="range"
                min="1.0"
                max="1.5"
                step="0.02"
                :value="repetitionPenalty"
                @input="emit('update:repetitionPenalty', Number(($event.target as HTMLInputElement).value))"
                class="w-full accent-pink-500 cursor-pointer"
              />
            </div>
          </div>

          <!-- Context Budget -->
          <div class="bg-[#141517] p-3.5 rounded-xl border border-[#25262a] space-y-2">
            <div class="flex justify-between items-center">
              <span class="text-gray-200 font-semibold">Context Budget Ceiling</span>
              <span class="font-mono text-blue-400 font-bold">{{ contextLimit }} tokens</span>
            </div>
            <div class="grid grid-cols-4 gap-2">
              <button
                v-for="ctx in [4096, 8192, 16384, 32768]"
                :key="ctx"
                type="button"
                @click="emit('update:contextLimit', ctx)"
                class="py-1.5 rounded-lg border text-xs font-mono transition-all"
                :class="
                  contextLimit === ctx
                    ? 'bg-blue-600/20 border-blue-500 text-blue-300 font-semibold'
                    : 'bg-[#18191d] border-[#2c2e33] text-gray-400 hover:text-white'
                "
              >
                {{ Math.round(ctx / 1024) }}k
              </button>
            </div>
          </div>

          <!-- Active Local Model & Detection -->
          <div class="bg-[#141517] p-3.5 rounded-xl border border-[#25262a] space-y-3">
            <div class="flex items-center justify-between">
              <div class="flex items-center gap-2">
                <Cpu class="w-4 h-4 text-pink-400" />
                <span class="text-gray-200 font-semibold text-xs">Active LLM Model</span>
              </div>
              <button
                type="button"
                @click="emit('refresh-runner')"
                :disabled="isScanningModels"
                class="flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-[#1f2025] hover:bg-[#282a30] text-gray-300 hover:text-white border border-[#31343c] text-[11px] font-medium transition-all"
              >
                <RefreshCw class="w-3 h-3 text-pink-400" :class="{ 'animate-spin': isScanningModels }" />
                <span>{{ isScanningModels ? 'Scanning...' : 'Scan Models' }}</span>
              </button>
            </div>

            <div class="flex gap-1.5">
              <input
                :value="customModelInput"
                @input="emit('update:customModelInput', ($event.target as HTMLInputElement).value)"
                @keydown.enter="emit('apply-custom-model')"
                placeholder="e.g. gemma-4-26b-a4b-abliterated or qwen2.5:14b"
                class="flex-1 bg-[#121316] border border-[#2c2e33] focus:border-pink-500/60 rounded-xl px-3 py-2 text-white font-mono text-xs outline-none select-text"
              />
              <button
                type="button"
                @click="emit('apply-custom-model')"
                class="px-3 py-2 rounded-xl bg-pink-600 hover:bg-pink-500 text-white font-semibold text-xs transition-all shadow-sm"
              >
                Apply
              </button>
            </div>

            <div v-if="runnerStatus.available_models && runnerStatus.available_models.length > 0" class="space-y-1.5 max-h-40 overflow-y-auto custom-scrollbar">
              <button
                v-for="m in runnerStatus.available_models"
                :key="m"
                type="button"
                @click="emit('select-model', m)"
                class="w-full text-left px-3 py-2 rounded-xl border flex items-center justify-between transition-all"
                :class="
                  m === runnerStatus.model_name
                    ? 'bg-pink-500/15 border-pink-500/50 text-white font-medium shadow-sm'
                    : 'bg-[#18191d] border-[#25262a] text-gray-300 hover:bg-[#202126] hover:text-white'
                "
              >
                <span class="font-mono text-xs truncate">{{ m }}</span>
                <Check v-if="m === runnerStatus.model_name" class="w-3.5 h-3.5 text-pink-400 flex-shrink-0" />
              </button>
            </div>
            <div v-else class="p-3 rounded-xl bg-[#18191d] border border-[#25262a] text-center space-y-1">
              <p class="text-xs text-gray-400">
                No models detected on <code class="text-pink-300 font-mono">{{ runnerStatus.base_url }}</code>
              </p>
              <p class="text-[11px] text-gray-500">
                Ensure LM Studio (port 1234) or Ollama (port 11434) is running, then click <strong>Scan Models</strong>.
              </p>
            </div>
          </div>

          <!-- Endpoint & Bearer Token -->
          <div class="bg-[#141517] p-3.5 rounded-xl border border-[#25262a] space-y-3">
            <div class="flex items-center gap-2">
              <Server class="w-4 h-4 text-blue-400" />
              <span class="text-gray-200 font-semibold text-xs">OpenAI-Compatible Endpoint & Token</span>
            </div>
            <div>
              <label class="text-[11px] text-gray-400 block mb-1">API Base URL</label>
              <input
                :value="runnerStatus.base_url"
                @input="emit('update:baseUrl', ($event.target as HTMLInputElement).value)"
                @change="emit('update-runner-config')"
                placeholder="http://127.0.0.1:1234/v1"
                class="w-full bg-[#121316] border border-[#2c2e33] focus:border-pink-500/60 rounded-xl px-3 py-2 text-white font-mono text-xs outline-none select-text"
              />
            </div>
            <div>
              <label class="text-[11px] text-gray-400 block mb-1">API Token / Key (Optional)</label>
              <input
                :value="apiToken"
                @input="emit('update:apiToken', ($event.target as HTMLInputElement).value)"
                type="password"
                placeholder="Paste token or leave empty if disabled"
                class="w-full bg-[#121316] border border-[#2c2e33] focus:border-pink-500/60 rounded-xl px-3 py-2 text-white font-mono text-xs outline-none select-text"
              />
            </div>
          </div>
        </div>

        <!-- TAB 2: Prompts -->
        <div v-else-if="settingsTab === 'prompt'" class="space-y-4">
          <div>
            <label class="text-gray-200 font-semibold block mb-1">Custom System Prompt / Jailbreak</label>
            <p class="text-[11px] text-gray-400 mb-2">Injected into the system block to enforce style, formatting, and perspective.</p>
            <textarea
              :value="customSystemPrompt"
              @input="emit('update:customSystemPrompt', ($event.target as HTMLTextAreaElement).value)"
              rows="5"
              class="w-full bg-[#141517] border border-[#2c2e33] focus:border-pink-500/60 rounded-xl p-3 text-white font-mono text-xs outline-none select-text"
            ></textarea>
          </div>

          <div>
            <label class="text-gray-200 font-semibold block mb-1">Post-History Instructions</label>
            <p class="text-[11px] text-gray-400 mb-2">Appended after chat history right before the final response.</p>
            <textarea
              :value="postHistoryInstructions"
              @input="emit('update:postHistoryInstructions', ($event.target as HTMLTextAreaElement).value)"
              rows="3"
              class="w-full bg-[#141517] border border-[#2c2e33] focus:border-pink-500/60 rounded-xl p-3 text-white font-mono text-xs outline-none select-text"
            ></textarea>
          </div>
        </div>

        <!-- TAB 3: Quick Persona -->
        <div v-else-if="settingsTab === 'persona'" class="space-y-4">
          <div>
            <label class="text-gray-200 font-semibold block mb-1">Your Display Name</label>
            <input
              :value="userProfile.name"
              @input="emit('update:userName', ($event.target as HTMLInputElement).value)"
              placeholder="e.g., You, Kaelen, Detective"
              class="w-full bg-[#141517] border border-[#2c2e33] focus:border-pink-500/60 rounded-xl px-3 py-2 text-white text-xs outline-none select-text"
            />
          </div>

          <div>
            <label class="text-gray-200 font-semibold block mb-1">Your Avatar Image URL</label>
            <input
              :value="userProfile.avatar"
              @input="emit('update:userAvatar', ($event.target as HTMLInputElement).value)"
              placeholder="https://... or data:image/..."
              class="w-full bg-[#141517] border border-[#2c2e33] focus:border-pink-500/60 rounded-xl px-3 py-2 text-white text-xs outline-none select-text"
            />
          </div>

          <div>
            <label class="text-gray-200 font-semibold block mb-1">Your Persona & Appearance Description</label>
            <textarea
              :value="userProfile.description"
              @input="emit('update:userDescription', ($event.target as HTMLTextAreaElement).value)"
              rows="4"
              placeholder="Describe your height, hair, clothing, weapons, or personality..."
              class="w-full bg-[#141517] border border-[#2c2e33] focus:border-pink-500/60 rounded-xl p-3 text-white text-xs outline-none select-text"
            ></textarea>
          </div>
        </div>

        <!-- TAB 4: Themes & Typography -->
        <div v-else class="space-y-6">
          <div>
            <div class="flex items-center justify-between mb-2">
              <div class="flex items-center gap-2">
                <Palette class="w-4 h-4 text-pink-400" />
                <label class="text-gray-200 font-semibold text-xs">Theme & Color Atmosphere</label>
              </div>
              <span class="text-[11px] text-pink-300 font-mono font-medium">{{ currentTheme.name }}</span>
            </div>
            <div class="grid grid-cols-2 gap-2.5">
              <button
                v-for="thm in Object.values(APP_THEMES)"
                :key="thm.id"
                type="button"
                @click="emit('update:activeTheme', thm.id)"
                class="p-3 rounded-xl border text-left transition-all relative flex flex-col justify-between"
                :style="{
                  backgroundColor: thm.bgCard,
                  borderColor: activeTheme === thm.id ? thm.accentColor : '#26282d',
                  boxShadow: activeTheme === thm.id ? `0 0 12px ${thm.accentColor}33` : 'none',
                }"
              >
                <div class="flex items-start justify-between mb-1.5">
                  <div>
                    <div class="text-xs font-bold" :style="{ color: thm.textMain }">{{ thm.name }}</div>
                    <div class="text-[10px] font-medium" :style="{ color: thm.accentColor }">{{ thm.category }}</div>
                  </div>
                  <div
                    class="w-4 h-4 rounded-full flex items-center justify-center border flex-shrink-0"
                    :style="{
                      borderColor: activeTheme === thm.id ? thm.accentColor : '#3c4049',
                      backgroundColor: activeTheme === thm.id ? thm.accentColor : 'transparent',
                    }"
                  >
                    <Check v-if="activeTheme === thm.id" class="w-2.5 h-2.5 text-black stroke-[3]" />
                  </div>
                </div>
                <p class="text-[10.5px] leading-tight mb-2.5" :style="{ color: thm.textMuted }">{{ thm.desc }}</p>
                <div class="flex items-center gap-1.5 pt-2 border-t" :style="{ borderColor: thm.borderColor }">
                  <span class="w-3.5 h-3.5 rounded-full border border-white/20" :style="{ backgroundColor: thm.bgMain }"></span>
                  <span class="w-3.5 h-3.5 rounded-full border border-white/20" :style="{ backgroundColor: thm.accentColor }"></span>
                  <span class="w-3.5 h-3.5 rounded-full border border-white/20" :style="{ backgroundColor: thm.userBubbleBg }"></span>
                  <span class="w-3.5 h-3.5 rounded-full border border-white/20" :style="{ backgroundColor: thm.botBubbleBg }"></span>
                </div>
              </button>
            </div>
          </div>

          <!-- Font Size -->
          <div class="bg-[#141517] p-3.5 rounded-xl border border-[#25262a] space-y-3">
            <div class="flex items-center justify-between">
              <div class="flex items-center gap-2">
                <Type class="w-4 h-4 text-pink-400" />
                <div>
                  <label class="text-gray-200 font-semibold block text-xs">Dialogue Text Size</label>
                  <span class="text-[11px] text-gray-400">Continuous adjustment from 12px to 26px</span>
                </div>
              </div>
              <span class="px-2.5 py-1 rounded-lg bg-pink-500/15 border border-pink-500/40 text-pink-300 font-mono font-bold text-xs">
                {{ fontSizePx }}px
              </span>
            </div>
            <input
              type="range"
              min="12"
              max="26"
              step="1"
              :value="fontSizePx"
              @input="emit('update:fontSizePx', Number(($event.target as HTMLInputElement).value))"
              class="w-full h-2 bg-[#252830] rounded-lg appearance-none cursor-pointer accent-pink-500"
            />
            <div class="grid grid-cols-6 gap-1.5">
              <button
                v-for="preset in [
                  { label: '12px', px: 12, name: 'Compact' },
                  { label: '14px', px: 14, name: 'Standard' },
                  { label: '16px', px: 16, name: 'Medium' },
                  { label: '18px', px: 18, name: 'Large' },
                  { label: '20px', px: 20, name: 'Novel' },
                  { label: '24px', px: 24, name: 'XL' },
                ]"
                :key="preset.px"
                type="button"
                @click="emit('update:fontSizePx', preset.px)"
                class="py-1.5 px-1 rounded-lg border text-center transition-all"
                :class="
                  fontSizePx === preset.px
                    ? 'bg-pink-600/20 border-pink-500 text-pink-300 font-bold'
                    : 'bg-[#18191d] border-[#2c2e33] text-gray-400 hover:text-white'
                "
              >
                <div class="text-[11px] font-mono">{{ preset.label }}</div>
                <div class="text-[9px] opacity-75">{{ preset.name }}</div>
              </button>
            </div>
          </div>

          <!-- Font Family -->
          <div class="bg-[#141517] p-3.5 rounded-xl border border-[#25262a] space-y-3">
            <div class="flex items-center gap-2">
              <AlignLeft class="w-4 h-4 text-pink-400" />
              <label class="text-gray-200 font-semibold text-xs">Roleplay Typeface Family</label>
            </div>
            <div class="grid grid-cols-1 sm:grid-cols-2 gap-2">
              <button
                v-for="ff in [
                  { id: 'sans', name: 'Modern Sans', font: 'Inter', desc: 'Crisp contemporary clarity', stack: 'Inter, sans-serif' },
                  { id: 'serif', name: 'Literary Serif', font: 'Merriweather', desc: 'Rich book immersion', stack: 'Merriweather, serif' },
                  { id: 'rounded', name: 'Warm Rounded', font: 'Quicksand', desc: 'Humanist gentle curves', stack: 'Quicksand, sans-serif' },
                  { id: 'mono', name: 'Terminal Script', font: 'JetBrains Mono', desc: 'Cyberpunk typewriter realism', stack: 'JetBrains Mono, monospace' },
                  { id: 'dyslexic', name: 'High Legibility', font: 'Lexend', desc: 'Enhanced glyph distinctions', stack: 'Lexend, sans-serif' },
                ]"
                :key="ff.id"
                type="button"
                @click="emit('update:fontFamily', ff.id)"
                class="p-2.5 rounded-xl border text-left transition-all"
                :class="
                  fontFamily === ff.id
                    ? 'bg-pink-600/15 border-pink-500 text-white'
                    : 'bg-[#18191d] border-[#2c2e33] text-gray-300 hover:text-white'
                "
              >
                <div class="flex items-center justify-between mb-1">
                  <span class="font-bold text-xs">{{ ff.name }}</span>
                  <span class="text-[10px] text-gray-400 font-mono">{{ ff.font }}</span>
                </div>
                <div class="text-[11px] text-gray-400" :style="{ fontFamily: ff.stack }">
                  "The quiet dawn breaks..."
                </div>
              </button>
            </div>
          </div>

          <!-- Line & Paragraph Spacing + Action/Dialogue Colors -->
          <div class="bg-[#141517] p-3.5 rounded-xl border border-[#25262a] space-y-3">
            <div class="grid grid-cols-2 gap-3">
              <div>
                <label class="text-gray-200 font-semibold block text-xs mb-1.5">Line Spacing</label>
                <div class="grid grid-cols-2 gap-1.5">
                  <button
                    v-for="lh in [
                      { id: 'tight', label: 'Tight', val: '1.35' },
                      { id: 'normal', label: 'Normal', val: '1.55' },
                      { id: 'relaxed', label: 'Relaxed', val: '1.75' },
                      { id: 'loose', label: 'Loose', val: '2.05' },
                    ]"
                    :key="lh.id"
                    type="button"
                    @click="emit('update:lineSpacing', lh.id as any)"
                    class="py-1.5 px-2 rounded-lg border text-center transition-all"
                    :class="
                      lineSpacing === lh.id
                        ? 'bg-pink-600/20 border-pink-500 text-pink-300 font-bold'
                        : 'bg-[#18191d] border-[#2c2e33] text-gray-400 hover:text-white'
                    "
                  >
                    <div class="text-[11px]">{{ lh.label }}</div>
                  </button>
                </div>
              </div>
              <div>
                <label class="text-gray-200 font-semibold block text-xs mb-1.5">Paragraph Gap</label>
                <div class="grid grid-cols-3 gap-1.5">
                  <button
                    v-for="ps in [
                      { id: 'compact', label: 'Compact' },
                      { id: 'normal', label: 'Standard' },
                      { id: 'relaxed', label: 'Spacious' },
                    ]"
                    :key="ps.id"
                    type="button"
                    @click="emit('update:paragraphSpacing', ps.id as any)"
                    class="py-2 px-1 rounded-lg border text-center transition-all"
                    :class="
                      paragraphSpacing === ps.id
                        ? 'bg-pink-600/20 border-pink-500 text-pink-300 font-bold'
                        : 'bg-[#18191d] border-[#2c2e33] text-gray-400 hover:text-white'
                    "
                  >
                    <div class="text-[11px]">{{ ps.label }}</div>
                  </button>
                </div>
              </div>
            </div>

            <div class="grid grid-cols-4 gap-1.5 pt-2 border-t border-[#25272e]">
              <button
                v-for="act in [
                  { id: 'pink', name: 'Rose Pink', color: '#f472b6' },
                  { id: 'cyan', name: 'Aqua Cyan', color: '#67e8f9' },
                  { id: 'purple', name: 'Lavender', color: '#d8b4fe' },
                  { id: 'emerald', name: 'Mint Green', color: '#6ee7b7' },
                  { id: 'amber', name: 'Amber Gold', color: '#fcd34d' },
                  { id: 'crimson', name: 'Blood Ruby', color: '#fda4af' },
                  { id: 'muted', name: 'Muted Silver', color: '#94a3b8' },
                  { id: 'theme', name: 'Match Theme', color: 'var(--accent-color)' },
                ]"
                :key="act.id"
                type="button"
                @click="emit('update:actionStyle', act.id)"
                class="py-1.5 px-2 rounded-lg border text-center transition-all flex items-center justify-center gap-1.5"
                :class="
                  actionStyle === act.id
                    ? 'bg-pink-600/20 border-pink-500 text-white font-bold'
                    : 'bg-[#18191d] border-[#2c2e33] text-gray-400 hover:text-white'
                "
              >
                <span class="w-2.5 h-2.5 rounded-full flex-shrink-0" :style="{ backgroundColor: act.color }"></span>
                <span class="text-[10px] truncate">{{ act.name }}</span>
              </button>
            </div>

            <div class="grid grid-cols-4 gap-1.5 pt-2 border-t border-[#25272e]">
              <button
                v-for="dlg in [
                  { id: 'white', name: 'Pure White' },
                  { id: 'warm', name: 'Candlelight' },
                  { id: 'accent', name: 'Theme Glow' },
                  { id: 'bright', name: 'Vivid Bold' },
                ]"
                :key="dlg.id"
                type="button"
                @click="emit('update:dialogueStyle', dlg.id)"
                class="py-1.5 px-2 rounded-lg border text-center transition-all"
                :class="
                  dialogueStyle === dlg.id
                    ? 'bg-pink-600/20 border-pink-500 text-pink-300 font-bold'
                    : 'bg-[#18191d] border-[#2c2e33] text-gray-400 hover:text-white'
                "
              >
                <div class="text-[10.5px] font-medium">{{ dlg.name }}</div>
              </button>
            </div>
          </div>

          <!-- Live Interactive Preview -->
          <div
            class="p-4 rounded-2xl border shadow-lg"
            :style="{ backgroundColor: currentTheme.botBubbleBg, borderColor: currentTheme.botBubbleBorder }"
          >
            <div class="flex items-center gap-2 mb-2 select-none">
              <div
                class="w-5 h-5 rounded-full flex items-center justify-center border"
                :style="{ borderColor: currentTheme.accentColor, backgroundColor: `${currentTheme.accentColor}25` }"
              >
                <User class="w-3 h-3" :style="{ color: currentTheme.accentColor }" />
              </div>
              <span class="text-xs font-semibold" :style="{ color: currentTheme.accentColor }">
                {{ activeCharacterName || 'Character' }}
              </span>
              <span class="text-[10px] px-1.5 py-0.5 rounded bg-black/40 text-gray-400 font-mono">
                {{ fontSizePx }}px • {{ fontFamily }}
              </span>
            </div>
            <ProseRenderer
              :text="samplePreviewText"
              :dialogueColor="resolvedDialogueColor"
              :actionColor="resolvedActionColor"
              :textMain="currentTheme.textMain"
              :paragraphSpacingClass="paragraphSpacingClass"
              :fontSizePx="fontSizePx"
              :lineHeight="lineHeightMultiplier"
              :fontFamily="activeFontFamilyStack"
            />
          </div>
        </div>
      </div>

      <!-- Footer -->
      <div class="flex justify-between items-center pt-2 border-t border-[#26282d]">
        <button
          type="button"
          @click="emit('reset-defaults')"
          class="px-3.5 py-2 rounded-xl bg-[#202126] hover:bg-[#2b2d34] text-xs text-gray-300 hover:text-white transition-all border border-[#2b2d34] flex items-center gap-1.5"
        >
          <RotateCcw class="w-3.5 h-3.5 text-gray-400" />
          <span>Reset All to Defaults</span>
        </button>
        <button
          type="button"
          @click="emit('close')"
          class="px-5 py-2 rounded-xl bg-pink-600 hover:bg-pink-500 text-xs text-white font-medium transition-all shadow-md"
        >
          Save & Close
        </button>
      </div>
    </div>
  </div>
</template>
