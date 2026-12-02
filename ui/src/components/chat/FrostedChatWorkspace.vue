<script setup lang="ts">
import { ref, computed, nextTick } from 'vue';
import {
  Sparkles, Send, Square, FastForward, ChevronLeft,
  ChevronRight, UserCheck, Brain, SlidersHorizontal, User
} from 'lucide-vue-next';
import { tokenizeSemanticProse } from '../../utils/semanticProseTokenizer';

export interface ChatMessageTurn {
  id: string;
  turnIndex: number;
  role: 'user' | 'assistant';
  speakerName: string;
  avatarUrl: string;
  thoughtText: string | null;
  proseText: string;
  swipeIndex: number;
  totalSwipes: number;
  isStreaming: boolean;
}

const props = defineProps<{
  turns: ChatMessageTurn[];
  characterName: string;
  activePersonaName: string;
  contextUsedTokens: number;
  contextMaxTokens: number;
  isGenerating: boolean;
  tokPerSec: number;
}>();

const emit = defineEmits<{
  (e: 'send', text: string): void;
  (e: 'stop'): void;
  (e: 'continue-last'): void;
  (e: 'swipe', payload: { turnIndex: number; direction: 'prev' | 'next' }): void;
  (e: 'toggle-persona-modal'): void;
  (e: 'toggle-inspector-drawer'): void;
}>();

const composerText = ref('');
const composerEl = ref<HTMLTextAreaElement | null>(null);
const openThoughts = ref<Record<string, boolean>>({});

function autoResizeTextarea() {
  const el = composerEl.value;
  if (!el) return;
  el.style.height = 'auto';
  el.style.height = `${Math.min(el.scrollHeight, 180)}px`;
}

function handleSend() {
  const trimmed = composerText.value.trim();
  if (!trimmed || props.isGenerating) return;
  emit('send', trimmed);
  composerText.value = '';
  nextTick(() => {
    if (composerEl.value) composerEl.value.style.height = 'auto';
  });
}

function insertQuickSyntax(prefix: string, suffix = '') {
  const el = composerEl.value;
  if (!el) return;
  const start = el.selectionStart;
  const end = el.selectionEnd;
  const selected = composerText.value.slice(start, end);
  composerText.value =
    composerText.value.slice(0, start) + prefix + selected + suffix + composerText.value.slice(end);
  nextTick(() => {
    el.focus();
    const cursor = start + prefix.length + selected.length;
    el.setSelectionRange(cursor, cursor);
    autoResizeTextarea();
  });
}

const contextPercent = computed(() =>
  Math.min(100, Math.round((props.contextUsedTokens / props.contextMaxTokens) * 100))
);
</script>

<template>
  <div class="relative flex flex-col h-screen w-full bg-zinc-950 text-zinc-100 overflow-hidden">
    <!-- Ambient Subtle Radial Backdrop Glow -->
    <div class="pointer-events-none absolute inset-0 bg-[radial-gradient(ellipse_at_top,_var(--tw-gradient-stops))] from-violet-950/20 via-zinc-950 to-zinc-950" />

    <!-- Decluttered Minimal Top Floating Header -->
    <header class="relative z-20 flex items-center justify-between px-6 py-3 border-b border-white/[0.06] bg-zinc-950/60 backdrop-blur-xl">
      <div class="flex items-center gap-3">
        <span class="h-2.5 w-2.5 rounded-full bg-emerald-400 shadow-[0_0_8px_#34d399]" />
        <h1 class="text-sm font-semibold tracking-tight text-zinc-100">{{ characterName }}</h1>
      </div>

      <div class="flex items-center gap-2.5">
        <!-- Active Persona Pill -->
        <button
          @click="emit('toggle-persona-modal')"
          class="px-3 py-1 rounded-full bg-white/[0.05] hover:bg-white/[0.1] border border-white/[0.08] text-xs text-sky-300 flex items-center gap-1.5 transition"
        >
          <UserCheck class="w-3.5 h-3.5"/>
          <span>{{ activePersonaName }}</span>
        </button>

        <!-- Compact Context Budget Pill -->
        <div class="px-3 py-1 rounded-full bg-white/[0.04] border border-white/[0.08] text-[11px] font-mono text-zinc-300 flex items-center gap-2">
          <span>{{ contextUsedTokens.toLocaleString() }} / {{ contextMaxTokens.toLocaleString() }} tok</span>
          <span
            class="px-1.5 py-0.2 rounded text-[10px]"
            :class="contextPercent > 85 ? 'bg-rose-500/20 text-rose-300' : 'bg-violet-500/20 text-violet-300'"
          >
            {{ contextPercent }}%
          </span>
        </div>

        <button
          @click="emit('toggle-inspector-drawer')"
          class="p-2 rounded-full bg-white/[0.05] hover:bg-white/[0.1] border border-white/[0.08] text-zinc-300 transition"
          title="Toggle Memory & Wardrobe Drawer"
        >
          <SlidersHorizontal class="w-4 h-4"/>
        </button>
      </div>
    </header>

    <!-- Scrollable Narrative Stream (Padded at bottom for floating frosted bar) -->
    <main class="relative z-10 flex-1 overflow-y-auto px-4 sm:px-8 pt-6 pb-44 space-y-6">
      <article
        v-for="turn in turns"
        :key="turn.id"
        class="max-w-3xl mx-auto rounded-2xl p-5 transition-all border"
        :class="turn.role === 'user'
          ? 'bg-white/[0.02] border-white/[0.06]'
          : 'bg-zinc-900/65 backdrop-blur-md border-white/[0.08] shadow-xl'"
      >
        <!-- Turn Header -->
        <div class="flex items-center justify-between mb-3">
          <div class="flex items-center gap-2.5">
            <img v-if="turn.avatarUrl" :src="turn.avatarUrl" :alt="turn.speakerName" class="w-7 h-7 rounded-full object-cover ring-1 ring-white/15" />
            <div v-else class="w-7 h-7 rounded-full bg-white/10 ring-1 ring-white/15 flex items-center justify-center">
              <User class="w-3.5 h-3.5 text-zinc-300" />
            </div>
            <span class="text-xs font-semibold" :class="turn.role === 'user' ? 'text-sky-300' : 'text-violet-300'">
              {{ turn.speakerName }}
            </span>
          </div>

          <!-- Collapsible Thought Pill -->
          <button
            v-if="turn.thoughtText"
            @click="openThoughts[turn.id] = !openThoughts[turn.id]"
            class="px-2.5 py-0.5 rounded-full bg-violet-500/10 hover:bg-violet-500/20 border border-violet-500/25 text-[11px] text-violet-300 flex items-center gap-1 transition"
          >
            <Brain class="w-3 h-3"/>
            <span>{{ openThoughts[turn.id] ? 'Hide Subtext' : 'Subtext' }}</span>
          </button>
        </div>

        <!-- Expanded Inner Monologue -->
        <div
          v-if="turn.thoughtText && openThoughts[turn.id]"
          class="mb-4 p-3 rounded-xl bg-black/40 border border-violet-500/20 text-xs font-mono text-zinc-400 italic whitespace-pre-wrap leading-relaxed"
        >
          {{ turn.thoughtText?.replace(/@ATTIRE:[^\n\r]*/gi, '').trim() }}
        </div>

        <!-- Unified Semantic Typography Stream (Zero Flicker between Streaming & Persisted) -->
        <div class="space-y-3.5 text-[15.5px] leading-[1.75] tracking-[0.01em]">
          <template v-for="para in tokenizeSemanticProse(turn.proseText, turn.isStreaming)" :key="para.id">
            <div
              v-if="para.isOocBanner"
              class="px-3.5 py-2 rounded-xl bg-amber-500/10 border border-amber-500/30 font-mono text-xs text-amber-200"
            >
              {{ para.spans[0]?.text }}
            </div>
            <p v-else class="text-zinc-200">
              <template v-for="span in para.spans" :key="span.key">
                <!-- Spoken Dialogue Token -->
                <span
                  v-if="span.kind === 'dialogue'"
                  class="rp-token-dialogue text-white font-medium bg-violet-500/[0.10] border-b border-violet-400/30 px-1 py-0.5 rounded-sm"
                >{{ span.text }}</span>

                <!-- Physical Action / Thought Prose Token -->
                <em
                  v-else-if="span.kind === 'action'"
                  class="rp-token-action text-zinc-300/85 italic font-serif"
                >{{ span.text }}</em>

                <!-- Bold Token -->
                <strong
                  v-else-if="span.kind === 'bold'"
                  class="font-bold text-white"
                >{{ span.text }}</strong>

                <!-- Inline Code Token -->
                <code
                  v-else-if="span.kind === 'code'"
                  class="font-mono text-xs px-1.5 py-0.5 rounded bg-black/40 border border-white/10 text-violet-300"
                >{{ span.text }}</code>

                <!-- Inline OOC Note -->
                <span
                  v-else-if="span.kind === 'ooc'"
                  class="rp-token-ooc font-mono text-xs text-amber-300 bg-amber-500/10 px-1.5 py-0.5 rounded"
                >{{ span.text }}</span>

                <!-- Standard Narrative Prose -->
                <span v-else class="rp-token-narrative text-zinc-200">{{ span.text }}</span>
              </template>
            </p>
          </template>
        </div>
      </article>
    </main>

    <!-- Floating Frosted-Glass Chat Dock (Responsive Viewport Anchored) -->
    <div class="pointer-events-none fixed inset-x-0 bottom-0 z-30 px-4 pb-5 pt-8 bg-gradient-to-t from-zinc-950 via-zinc-950/80 to-transparent">
      <div class="pointer-events-auto max-w-3xl mx-auto rounded-3xl bg-zinc-900/65 backdrop-blur-xl border border-white/[0.12] shadow-[0_20px_50px_rgba(0,0,0,0.75)] p-3 transition-all">
        <!-- Micro-Action Ribbon -->
        <div class="flex items-center justify-between gap-2 px-2 pb-2 mb-2 border-b border-white/[0.07] text-xs">
          <div class="flex items-center gap-1.5">
            <button
              @click="insertQuickSyntax('*', '*')"
              class="px-2.5 py-1 rounded-full bg-white/[0.05] hover:bg-white/[0.1] text-zinc-300 flex items-center gap-1 transition"
            >
              <Sparkles class="w-3 h-3 text-violet-400"/> *Action*
            </button>
            <button
              @click="insertQuickSyntax('(OOC: ', ')')"
              class="px-2.5 py-1 rounded-full bg-white/[0.05] hover:bg-white/[0.1] text-zinc-300 transition"
            >
              (OOC)
            </button>
            <button
              @click="emit('continue-last')"
              :disabled="isGenerating"
              class="px-2.5 py-1 rounded-full bg-white/[0.05] hover:bg-white/[0.1] disabled:opacity-40 text-zinc-300 flex items-center gap-1 transition"
            >
              <FastForward class="w-3 h-3 text-emerald-400"/> Continue
            </button>
          </div>

          <!-- Quick Swipe Controls for Latest Assistant Turn -->
          <div class="flex items-center gap-2 font-mono text-[11px] text-zinc-400">
            <span v-if="isGenerating" class="text-emerald-400 animate-pulse">
              {{ tokPerSec.toFixed(1) }} tok/s
            </span>
            <div
              v-if="turns.length > 0 && turns[turns.length - 1].role === 'assistant'"
              class="flex items-center gap-1 bg-black/40 border border-white/[0.08] rounded-full px-2 py-0.5"
            >
              <button
                @click="emit('swipe', { turnIndex: turns.length - 1, direction: 'prev' })"
                :disabled="isGenerating || turns[turns.length - 1].swipeIndex === 0"
                class="hover:text-white disabled:opacity-30"
              >
                <ChevronLeft class="w-3.5 h-3.5"/>
              </button>
              <span class="text-zinc-200 px-1">
                {{ turns[turns.length - 1].swipeIndex + 1 }}/{{ turns[turns.length - 1].totalSwipes }}
              </span>
              <button
                @click="emit('swipe', { turnIndex: turns.length - 1, direction: 'next' })"
                :disabled="isGenerating"
                class="hover:text-white disabled:opacity-30"
              >
                <ChevronRight class="w-3.5 h-3.5"/>
              </button>
            </div>
          </div>
        </div>

        <!-- Auto-Expanding Input Row -->
        <div class="flex items-end gap-2 px-1">
          <textarea
            ref="composerEl"
            v-model="composerText"
            @input="autoResizeTextarea"
            @keydown.enter.exact.prevent="handleSend"
            rows="1"
            :placeholder="`Message ${characterName} as ${activePersonaName}...`"
            class="w-full bg-transparent text-sm text-zinc-100 placeholder-zinc-500 focus:outline-none resize-none max-h-44 py-1.5 px-2 leading-relaxed"
          />

          <button
            v-if="isGenerating"
            @click="emit('stop')"
            class="h-9 px-4 rounded-2xl bg-rose-600 hover:bg-rose-500 text-white text-xs font-semibold flex items-center gap-1.5 shrink-0 shadow-lg"
          >
            <Square class="w-3.5 h-3.5 fill-current"/> Stop
          </button>
          <button
            v-else
            @click="handleSend"
            :disabled="!composerText.trim()"
            class="h-9 px-4 rounded-2xl bg-violet-600 hover:bg-violet-500 disabled:opacity-35 text-white text-xs font-semibold flex items-center gap-1.5 shrink-0 shadow-lg transition"
          >
            <Send class="w-3.5 h-3.5"/> Send
          </button>
        </div>
      </div>
    </div>
  </div>
</template>
