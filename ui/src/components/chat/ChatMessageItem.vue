<script setup lang="ts">
import { computed } from 'vue';
import {
  User,
  ChevronLeft,
  ChevronRight,
  Brain,
  Check,
  Copy,
  Pencil,
  RotateCcw,
  FastForward,
  GitBranch,
  Trash2,
  AlertTriangle,
  Info,
  Settings,
} from 'lucide-vue-next';
import ProseRenderer from './ProseRenderer.vue';
import { parseRoleplayProse } from '../../utils/proseParser';
import { formatErrorReport } from '../../utils/errorDiagnostics';
import type { Message, ThemeDefinition } from '../../types/roleplay';

const props = defineProps<{
  msg: Message;
  index: number;
  isStreaming: boolean;
  characterName: string;
  characterAvatar: string;
  userName: string;
  userAvatar: string;
  currentTheme: ThemeDefinition;
  fontSizePx: number;
  lineHeightMultiplier: number;
  paragraphSpacingClass: string;
  activeFontFamilyStack: string;
  resolvedDialogueColor: string;
  resolvedActionColor: string;
}>();

const emit = defineEmits<{
  (e: 'prev-swipe', msg: Message): void;
  (e: 'next-swipe', msg: Message): void;
  (e: 'regenerate', index: number): void;
  (e: 'continue-turn', index: number): void;
  (e: 'branch', index: number): void;
  (e: 'delete', index: number): void;
  (e: 'copy', text: string, msg: Message): void;
  (e: 'start-edit', msg: Message): void;
  (e: 'save-edit', msg: Message): void;
  (e: 'cancel-edit', msg: Message): void;
  (e: 'copy-error', msg: Message): void;
  (e: 'open-settings'): void;
}>();

const effectiveThought = computed(() => {
  const direct = (props.msg.thought || '').replace(/@ATTIRE:[^\n\r]*/gi, '').trim();
  if (direct) return direct;
  return parseRoleplayProse(props.msg.dialogue).thought?.content || '';
});

const thoughtTokenCount = computed(() =>
  Math.max(1, Math.round(effectiveThought.value.length / 3.8))
);

const technicalTrace = computed(() => {
  if (!props.msg.errorDetails) return '';
  return formatErrorReport(props.msg.errorDetails, props.characterName, props.userName);
});
</script>

<template>
  <div class="flex flex-col group relative w-full">
    <!-- Message Header -->
    <div class="flex items-center justify-between mb-1.5 px-1 select-none text-[11px] text-gray-400">
      <div class="flex items-center gap-2">
        <div
          class="w-6 h-6 rounded-full overflow-hidden flex items-center justify-center border flex-shrink-0"
          :class="msg.role === 'user' ? 'border-blue-500/40 bg-blue-950/40' : 'border-pink-500/40 bg-pink-950/40'"
        >
          <template v-if="msg.role === 'user'">
            <img v-if="userAvatar" :src="userAvatar" :alt="userName" class="w-full h-full object-cover" />
            <User v-else class="w-3 h-3 text-blue-400" />
          </template>
          <template v-else>
            <img v-if="characterAvatar" :src="characterAvatar" :alt="characterName" class="w-full h-full object-cover" />
            <User v-else class="w-3 h-3 text-pink-400" />
          </template>
        </div>

        <span class="font-semibold text-xs" :class="msg.role === 'user' ? 'text-blue-300' : 'text-pink-300'">
          {{ msg.role === 'user' ? userName : characterName }}
        </span>

        <span
          class="text-[9px] px-1.5 py-0.5 rounded font-mono font-bold uppercase tracking-wider"
          :class="
            msg.role === 'user'
              ? 'bg-blue-950/50 text-blue-300 border border-blue-500/30'
              : 'bg-pink-950/50 text-pink-300 border border-pink-500/30'
          "
        >
          {{ msg.role === 'user' ? 'You' : 'Character' }}
        </span>
      </div>

      <!-- Assistant Swipe Navigator -->
      <div
        v-if="msg.role === 'assistant' && !msg.isError"
        class="flex items-center gap-1 bg-[#1a1b1e] px-2 py-0.5 rounded-full border border-[#2c2e33] text-[10px]"
      >
        <button
          type="button"
          @click="emit('prev-swipe', msg)"
          :disabled="(msg.currentSwipe ?? 0) <= 0"
          class="hover:text-white disabled:opacity-30 transition-all p-0.5"
          aria-label="Previous swipe variant"
          title="Previous swipe variant"
        >
          <ChevronLeft class="w-3 h-3" />
        </button>
        <span class="font-mono text-gray-300 font-medium">
          {{ (msg.currentSwipe ?? 0) + 1 }} / {{ Math.max(1, msg.swipes?.length || 1) }}
        </span>
        <button
          type="button"
          @click="emit('next-swipe', msg)"
          :disabled="!msg.swipes || (msg.currentSwipe ?? 0) >= msg.swipes.length - 1"
          class="hover:text-white disabled:opacity-30 transition-all p-0.5"
          aria-label="Next swipe variant"
          title="Next swipe variant"
        >
          <ChevronRight class="w-3 h-3" />
        </button>
        <button
          type="button"
          @click="emit('regenerate', index)"
          :disabled="isStreaming"
          class="hover:text-pink-300 disabled:opacity-30 transition-all px-1 text-pink-400 font-bold hover:scale-110"
          aria-label="Generate new swipe variant"
          title="Generate new swipe variant"
        >
          +
        </button>
      </div>
    </div>

    <!-- Standard Message Bubble -->
    <div
      v-if="!msg.isError"
      class="w-full p-4 leading-relaxed border rounded-2xl shadow-md transition-all relative group/bubble"
      :style="{
        backgroundColor: msg.role === 'user' ? currentTheme.userBubbleBg : currentTheme.botBubbleBg,
        borderColor: msg.role === 'user' ? currentTheme.userBubbleBorder : currentTheme.botBubbleBorder,
      }"
    >
      <!-- Inner Monologue Accordion -->
      <div
        v-if="msg.role === 'assistant' && effectiveThought"
        class="mb-3.5 border-b border-[#2c2e33] pb-2 select-none"
      >
        <button
          type="button"
          @click="msg.showThought = !msg.showThought"
          :aria-expanded="Boolean(msg.showThought)"
          class="w-full text-left px-2.5 py-1.5 rounded-lg bg-purple-950/25 hover:bg-purple-950/45 border border-purple-500/30 flex items-center justify-between text-xs font-mono text-purple-300 transition-all group/thought"
        >
          <div class="flex items-center gap-2">
            <Brain class="w-3.5 h-3.5 text-purple-400 group-hover/thought:scale-110 transition-transform" />
            <span class="font-semibold">Inner Monologue</span>
            <span class="text-[10px] text-purple-400/80">
              ({{ thoughtTokenCount }} tok<template v-if="msg.thoughtDurationMs"> · {{ (msg.thoughtDurationMs / 1000).toFixed(1) }}s</template>)
            </span>
          </div>
          <span class="text-[10px] text-gray-400 font-mono">
            {{ msg.showThought ? '▲ Hide' : '▼ Expand' }}
          </span>
        </button>
        <div
          v-if="msg.showThought"
          class="mt-2 p-3 bg-[#101114] rounded-xl font-mono text-xs text-purple-200/85 leading-relaxed border border-purple-500/20 select-text whitespace-pre-wrap"
        >
          {{ effectiveThought }}
        </div>
      </div>

      <!-- Inline Edit Mode -->
      <div v-if="msg.isEditing" class="space-y-2">
        <textarea
          v-model="msg.editText"
          rows="4"
          @keydown.ctrl.enter.prevent="emit('save-edit', msg)"
          @keydown.esc.prevent="emit('cancel-edit', msg)"
          class="w-full bg-[#121316] border border-pink-500/50 rounded-xl p-3 text-white text-sm outline-none resize-y select-text"
        ></textarea>
        <div class="flex justify-between items-center">
          <span class="text-[10px] text-gray-500 font-mono">Ctrl+Enter to save · Esc to cancel</span>
          <div class="flex gap-2">
            <button
              type="button"
              @click="emit('cancel-edit', msg)"
              class="px-3 py-1 rounded-lg bg-[#25262b] hover:bg-[#2c2e33] text-xs text-gray-300"
            >
              Cancel
            </button>
            <button
              type="button"
              @click="emit('save-edit', msg)"
              class="px-3 py-1 rounded-lg bg-pink-600 hover:bg-pink-500 text-xs text-white font-medium"
            >
              Save
            </button>
          </div>
        </div>
      </div>

      <!-- Semantic Prose AST Renderer -->
      <ProseRenderer
        v-else
        :text="msg.dialogue"
        :dialogueColor="resolvedDialogueColor"
        :actionColor="resolvedActionColor"
        :textMain="currentTheme.textMain"
        :paragraphSpacingClass="paragraphSpacingClass"
        :fontSizePx="fontSizePx"
        :lineHeight="lineHeightMultiplier"
        :fontFamily="activeFontFamilyStack"
      />

      <!-- Action Bar (Visible on hover OR keyboard focus-within) -->
      <div
        v-if="!msg.isEditing"
        class="absolute -bottom-3 right-3 opacity-0 group-hover/bubble:opacity-100 focus-within:opacity-100 transition-opacity bg-[#141517] border border-[#2c2e33] rounded-lg px-1.5 py-1 flex items-center gap-1 shadow-xl select-none z-10"
      >
        <button
          type="button"
          @click="emit('copy', msg.dialogue, msg)"
          class="p-1 rounded hover:bg-[#25262b] text-gray-400 hover:text-white transition-all"
          aria-label="Copy message"
          title="Copy message to clipboard"
        >
          <Check v-if="msg.copied" class="w-3.5 h-3.5 text-emerald-400" />
          <Copy v-else class="w-3.5 h-3.5" />
        </button>

        <button
          type="button"
          @click="emit('start-edit', msg)"
          class="p-1 rounded hover:bg-[#25262b] text-gray-400 hover:text-white transition-all"
          aria-label="Edit message"
          title="Edit message"
        >
          <Pencil class="w-3.5 h-3.5" />
        </button>

        <button
          v-if="msg.role === 'assistant'"
          type="button"
          @click="emit('regenerate', index)"
          :disabled="isStreaming"
          class="p-1 rounded hover:bg-[#25262b] text-gray-400 hover:text-white disabled:opacity-30 transition-all"
          aria-label="Regenerate reply"
          title="Regenerate reply (New swipe)"
        >
          <RotateCcw class="w-3.5 h-3.5 text-pink-400" />
        </button>

        <button
          v-if="msg.role === 'assistant'"
          type="button"
          @click="emit('continue-turn', index)"
          :disabled="isStreaming"
          class="p-1 rounded hover:bg-[#25262b] text-gray-400 hover:text-blue-300 disabled:opacity-30 transition-all"
          aria-label="Continue response"
          title="Continue response seamlessly"
        >
          <FastForward class="w-3.5 h-3.5 text-blue-400" />
        </button>

        <button
          type="button"
          @click="emit('branch', index)"
          :disabled="isStreaming"
          class="p-1 rounded hover:bg-[#25262b] text-gray-400 hover:text-purple-300 disabled:opacity-30 transition-all"
          aria-label="Branch chat from here"
          title="Branch / Fork new chat from this message"
        >
          <GitBranch class="w-3.5 h-3.5 text-purple-400" />
        </button>

        <button
          type="button"
          @click="emit('delete', index)"
          class="p-1 rounded hover:bg-[#25262b] text-gray-400 hover:text-red-400 transition-all"
          aria-label="Delete message"
          title="Delete message"
        >
          <Trash2 class="w-3.5 h-3.5" />
        </button>
      </div>
    </div>

    <!-- Error Diagnostic Card -->
    <div
      v-else
      class="max-w-3xl rounded-2xl p-4 leading-relaxed border border-red-500/40 bg-red-950/30 text-gray-200 rounded-tl-sm shadow-xl space-y-3 select-text"
    >
      <div class="flex items-center justify-between pb-2 border-b border-red-900/50 gap-2">
        <div class="flex items-center gap-2 text-red-400 font-semibold text-xs">
          <AlertTriangle class="w-4 h-4 text-red-400" />
          <span>Runner / LLM Inference Error</span>
        </div>

        <button
          v-if="msg.errorDetails"
          type="button"
          @click="emit('copy-error', msg)"
          class="px-2.5 py-1 bg-red-900/40 hover:bg-red-900/70 text-red-200 border border-red-700/60 rounded-lg flex items-center gap-1.5 text-xs font-medium transition-all shadow-sm"
        >
          <Check v-if="msg.errorCopied" class="w-3.5 h-3.5 text-emerald-400" />
          <Copy v-else class="w-3.5 h-3.5" />
          <span>{{ msg.errorCopied ? 'Copied Full Report!' : 'Copy Error Details' }}</span>
        </button>
      </div>

      <div class="text-xs space-y-1.5">
        <div class="text-red-200 font-medium">{{ msg.dialogue }}</div>
        <div
          v-if="msg.errorDetails?.suggestion"
          class="text-gray-300 text-[11px] bg-[#121316] p-2.5 rounded-lg border border-[#25272c] flex items-start gap-2"
        >
          <Info class="w-3.5 h-3.5 text-blue-400 mt-0.5 flex-shrink-0" />
          <span>{{ msg.errorDetails.suggestion }}</span>
        </div>
      </div>

      <div v-if="msg.errorDetails" class="space-y-1.5 pt-1">
        <button
          type="button"
          @click="msg.errorDetails.showTechnical = !msg.errorDetails.showTechnical"
          class="text-[11px] text-gray-400 hover:text-gray-200 flex items-center gap-1 font-mono transition-all select-none"
        >
          <span>{{ msg.errorDetails.showTechnical ? '[-] Hide Raw Technical Trace' : '[+] View Raw Technical Trace' }}</span>
        </button>
        <div
          v-if="msg.errorDetails.showTechnical"
          class="p-2.5 bg-[#0f1012] border border-red-900/30 rounded-lg font-mono text-[11px] text-red-300/90 whitespace-pre-wrap select-text max-h-48 overflow-y-auto custom-scrollbar"
        >
          {{ technicalTrace }}
        </div>
      </div>

      <div class="flex items-center justify-end gap-2 pt-1 border-t border-red-900/30 select-none">
        <button
          type="button"
          @click="emit('open-settings')"
          class="px-3 py-1 rounded bg-[#1c1d22] hover:bg-[#25272e] text-[11px] text-gray-300 hover:text-white transition-all flex items-center gap-1 border border-[#2c2e33]"
        >
          <Settings class="w-3 h-3" /> Engine Settings
        </button>
        <button
          type="button"
          @click="emit('delete', index)"
          class="px-3 py-1 rounded bg-[#1c1d22] hover:bg-[#25272e] text-[11px] text-gray-400 hover:text-red-300 transition-all flex items-center gap-1"
        >
          <Trash2 class="w-3 h-3" /> Dismiss
        </button>
        <button
          type="button"
          @click="emit('regenerate', index)"
          :disabled="isStreaming"
          class="px-3 py-1 rounded bg-pink-600/30 hover:bg-pink-600/50 text-pink-200 border border-pink-500/40 text-[11px] font-medium transition-all flex items-center gap-1"
        >
          <RotateCcw class="w-3 h-3 text-pink-400" /> Retry Turn
        </button>
      </div>
    </div>
  </div>
</template>
