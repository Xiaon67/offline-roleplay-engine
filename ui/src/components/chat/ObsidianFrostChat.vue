<script setup lang="ts">
import { ref, computed, watch, nextTick, onMounted, onUnmounted } from 'vue';
import {
  ArrowLeft, Sparkles, Send, Square, RotateCcw, FastForward,
  ChevronLeft, ChevronRight, UserCheck, Brain, SlidersHorizontal,
  History, Shirt, MapPin, Edit3, GitFork, Trash2, Check, X,
  ArrowDown, Plus, MessageSquarePlus, ShieldAlert
} from 'lucide-vue-next';
import { tokenizeSemanticProse } from '../../utils/semanticProseTokenizer';

export interface SwipeVariant {
  swipeIndex: number;
  id: string;
  thoughtText: string | null;
  proseText: string;
  tokenCount: number;
  tokensPerSec?: number;
}

export interface ChatTurn {
  turnIndex: number;
  role: 'user' | 'assistant';
  speakerName: string;
  avatarUrl: string;
  activeSwipeIndex: number;
  swipes: SwipeVariant[];
  isStreaming?: boolean;
}

export interface PersonaOption {
  id: string;
  name: string;
  avatarUrl: string | null;
  pronouns: string;
  tagline: string;
}

export interface SessionSummary {
  id: string;
  title: string;
  turnCount: number;
  updatedAt: string;
  isActive: boolean;
}

export interface GarmentItemState {
  id: string;
  name: string;
  status: 'worn' | 'displaced' | 'damaged' | 'removed';
  detail?: string;
}

export interface LettaMemoryTelemetry {
  currentMood: string;
  sceneLocation: string;
  trustScore: number; // -100 to +100
  intimacyStage: string;
  hiddenGoal: string;
  characterGarments: GarmentItemState[];
  userGarments: GarmentItemState[];
}

const props = defineProps<{
  sessionId: string;
  characterName: string;
  characterAvatar: string;
  isConnected: boolean;
  turns: ChatTurn[];
  activePersona: PersonaOption;
  personas: PersonaOption[];
  sessions: SessionSummary[];
  memory: LettaMemoryTelemetry;
  contextUsedTokens: number;
  contextMaxTokens: number;
  isGenerating: boolean;
  liveTokensPerSec: number;
}>();

const emit = defineEmits<{
  (e: 'navigate-back'): void;
  (e: 'send-message', text: string): void;
  (e: 'stop-generation'): void;
  (e: 'continue-generation'): void;
  (e: 'regenerate-last'): void;
  (e: 'swipe-turn', payload: { turnIndex: number; targetSwipeIndex: number }): void;
  (e: 'edit-turn', payload: { turnIndex: number; newText: string }): void;
  (e: 'fork-turn', turnIndex: number): void;
  (e: 'delete-turn', turnIndex: number): void;
  (e: 'select-persona', personaId: string): void;
  (e: 'open-persona-manager'): void;
  (e: 'switch-session', sessionId: string): void;
  (e: 'create-new-session'): void;
  (e: 'toggle-garment-status', payload: { actor: 'char' | 'user'; garmentId: string }): void;
}>();

// Off-Canvas Drawers & Popovers (Hidden by default for maximum breathing room)
const leftHistoryDrawerOpen = ref(false);
const rightInspectorDrawerOpen = ref(false);
const personaPopoverOpen = ref(false);

// Per-Turn UI State
const expandedThoughts = ref<Record<number, boolean>>({});
const editingTurnIndex = ref<number | null>(null);
const editBuffer = ref('');

// Floating Composer & Viewport Anchoring State
const composerText = ref('');
const composerTextareaRef = ref<HTMLTextAreaElement | null>(null);
const dockIslandRef = ref<HTMLElement | null>(null);
const scrollContainerRef = ref<HTMLElement | null>(null);
const dockHeightPx = ref(128);
const isAutoScrollLocked = ref(true);

let dockResizeObserver: ResizeObserver | null = null;

// Computed Context Budget Styling (Emerald -> Violet -> Rose)
const contextPercent = computed(() =>
  Math.min(100, Math.round((props.contextUsedTokens / Math.max(1, props.contextMaxTokens)) * 100))
);

const contextBadgeClasses = computed(() => {
  if (contextPercent.value >= 85) {
    return 'bg-rose-500/15 text-rose-300 border-rose-500/30';
  }
  if (contextPercent.value >= 60) {
    return 'bg-violet-500/15 text-violet-300 border-violet-500/30';
  }
  return 'bg-emerald-500/15 text-emerald-300 border-emerald-500/30';
});

const latestAssistantTurn = computed(() => {
  for (let i = props.turns.length - 1; i >= 0; i--) {
    if (props.turns[i].role === 'assistant') return props.turns[i];
  }
  return null;
});

// Auto-Resize Composer (38px single line -> 180px max height)
function resizeComposer() {
  const el = composerTextareaRef.value;
  if (!el) return;
  el.style.height = '38px';
  const nextHeight = Math.min(el.scrollHeight, 180);
  el.style.height = `${Math.max(38, nextHeight)}px`;
}

function insertQuickChip(prefix: string, suffix = '') {
  const el = composerTextareaRef.value;
  if (!el) return;
  const start = el.selectionStart;
  const end = el.selectionEnd;
  const selected = composerText.value.slice(start, end);
  composerText.value =
    composerText.value.slice(0, start) + prefix + selected + suffix + composerText.value.slice(end);

  nextTick(() => {
    el.focus();
    const caret = start + prefix.length + selected.length;
    el.setSelectionRange(caret, caret);
    resizeComposer();
  });
}

function submitMessage() {
  const clean = composerText.value.trim();
  if (!clean || props.isGenerating) return;
  isAutoScrollLocked.value = true;
  emit('send-message', clean);
  composerText.value = '';
  nextTick(() => {
    resizeComposer();
    scrollToBottom('smooth');
  });
}

function handleComposerKeydown(e: KeyboardEvent) {
  if (e.key === 'Enter' && !e.shiftKey) {
    e.preventDefault();
    submitMessage();
  } else if (e.key === 'Escape' && props.isGenerating) {
    e.preventDefault();
    emit('stop-generation');
  }
}

// Swipe Navigation Helper
function stepSwipe(turn: ChatTurn, delta: -1 | 1) {
  if (props.isGenerating) return;
  const nextIdx = turn.activeSwipeIndex + delta;
  if (nextIdx < 0) return;
  if (nextIdx >= turn.swipes.length) {
    // Swiping past the final variant triggers a new regeneration swipe
    if (turn.turnIndex === props.turns[props.turns.length - 1]?.turnIndex) {
      emit('regenerate-last');
    }
    return;
  }
  emit('swipe-turn', { turnIndex: turn.turnIndex, targetSwipeIndex: nextIdx });
}

// Inline Turn Editing
function beginEdit(turn: ChatTurn) {
  const active = turn.swipes[turn.activeSwipeIndex];
  if (!active) return;
  editingTurnIndex.value = turn.turnIndex;
  editBuffer.value = active.proseText;
}

function commitEdit(turnIndex: number) {
  const clean = editBuffer.value.trim();
  if (!clean) return;
  emit('edit-turn', { turnIndex, newText: clean });
  editingTurnIndex.value = null;
}

// Scroll Anchoring Logic
function onMessageStreamScroll() {
  const el = scrollContainerRef.value;
  if (!el) return;
  const distanceFromBottom = el.scrollHeight - el.scrollTop - el.clientHeight;
  isAutoScrollLocked.value = distanceFromBottom < 48;
}

function scrollToBottom(behavior: ScrollBehavior = 'auto') {
  const el = scrollContainerRef.value;
  if (!el) return;
  el.scrollTo({ top: el.scrollHeight, behavior });
  isAutoScrollLocked.value = true;
}

// Watch streaming token growth and maintain bottom lock
watch(
  () => props.turns.map((t) => t.swipes[t.activeSwipeIndex]?.proseText.length || 0).join(','),
  () => {
    if (isAutoScrollLocked.value) {
      nextTick(() => scrollToBottom('auto'));
    }
  }
);

// Global Keyboard Accelerators (Esc & Alt+Left/Right Swiping)
function handleGlobalKeydown(e: KeyboardEvent) {
  if (e.key === 'Escape') {
    if (personaPopoverOpen.value) personaPopoverOpen.value = false;
    else if (rightInspectorDrawerOpen.value) rightInspectorDrawerOpen.value = false;
    else if (leftHistoryDrawerOpen.value) leftHistoryDrawerOpen.value = false;
    else if (props.isGenerating) emit('stop-generation');
  } else if (e.altKey && (e.key === 'ArrowLeft' || e.key === 'ArrowRight') && latestAssistantTurn.value) {
    e.preventDefault();
    stepSwipe(latestAssistantTurn.value, e.key === 'ArrowLeft' ? -1 : 1);
  }
}

onMounted(() => {
  resizeComposer();
  scrollToBottom('auto');
  window.addEventListener('keydown', handleGlobalKeydown);

  if (dockIslandRef.value) {
    dockResizeObserver = new ResizeObserver((entries) => {
      for (const entry of entries) {
        const prevHeight = dockHeightPx.value;
        const nextHeight = Math.ceil(entry.contentRect.height);
        dockHeightPx.value = nextHeight;
        if (isAutoScrollLocked.value && nextHeight > prevHeight && scrollContainerRef.value) {
          scrollContainerRef.value.scrollTop += nextHeight - prevHeight;
        }
      }
    });
    dockResizeObserver.observe(dockIslandRef.value);
  }
});

onUnmounted(() => {
  window.removeEventListener('keydown', handleGlobalKeydown);
  dockResizeObserver?.disconnect();
});
</script>

<template>
  <div class="relative flex flex-col h-[100dvh] w-full bg-[#09090b] text-zinc-100 overflow-hidden select-none">
    <!-- Subtle Obsidian Radial Ambient Mesh -->
    <div
      class="pointer-events-none absolute inset-0 z-0 bg-[radial-gradient(ellipse_80%_50%_at_50%_-10%,rgba(124,58,237,0.13),transparent)]"
    />

    <!-- 1. MINIMALIST TOP FLOATING NAV BAR -->
    <header
      class="relative z-20 h-14 px-4 sm:px-6 shrink-0 flex items-center justify-between bg-zinc-950/60 backdrop-blur-xl border-b border-white/[0.06]"
    >
      <!-- Left: Back, Status Beacon, Character Identity & Timeline Drawer Toggle -->
      <div class="flex items-center gap-3 min-w-0">
        <button
          @click="emit('navigate-back')"
          class="p-2 rounded-full text-zinc-400 hover:text-zinc-100 hover:bg-white/[0.06] transition"
          title="Back to Character Library"
        >
          <ArrowLeft class="w-4 h-4" />
        </button>

        <button
          @click="leftHistoryDrawerOpen = !leftHistoryDrawerOpen"
          class="p-2 rounded-full text-zinc-400 hover:text-zinc-100 hover:bg-white/[0.06] transition"
          title="Toggle Chat Timelines"
        >
          <History class="w-4 h-4" />
        </button>

        <div class="flex items-center gap-2.5 min-w-0">
          <div class="relative shrink-0">
            <img
              :src="characterAvatar"
              :alt="characterName"
              class="w-8 h-8 rounded-full object-cover ring-1 ring-white/15"
            />
            <span
              class="absolute -bottom-0.5 -right-0.5 w-2.5 h-2.5 rounded-full ring-2 ring-zinc-950"
              :class="isConnected ? 'bg-emerald-400 shadow-[0_0_8px_#34d399]' : 'bg-rose-500'"
            />
          </div>

          <div class="truncate">
            <h1 class="text-sm font-semibold tracking-tight text-zinc-100 truncate">
              {{ characterName }}
            </h1>
            <p class="text-[11px] text-zinc-400 flex items-center gap-1 truncate">
              <MapPin class="w-3 h-3 text-violet-400 shrink-0" />
              <span class="truncate">{{ memory.sceneLocation || 'Active Scene' }}</span>
            </p>
          </div>
        </div>
      </div>

      <!-- Right: Active Persona Pill + Context Budget Gauge + Inspector Drawer Toggle -->
      <div class="flex items-center gap-2.5">
        <!-- Active Persona Quick-Switch Pill -->
        <div class="relative">
          <button
            @click="personaPopoverOpen = !personaPopoverOpen"
            class="h-8 px-3 rounded-full bg-white/[0.04] hover:bg-white/[0.08] border border-white/[0.08] flex items-center gap-2 text-xs text-zinc-200 transition"
          >
            <UserCheck class="w-3.5 h-3.5 text-sky-400" />
            <span class="font-medium max-w-[110px] truncate">{{ activePersona.name }}</span>
          </button>

          <!-- Frosted Persona Quick-Switch Popover -->
          <div
            v-if="personaPopoverOpen"
            class="absolute right-0 mt-2 w-64 rounded-2xl bg-zinc-900/90 backdrop-blur-2xl border border-white/[0.12] shadow-2xl p-2 z-50 space-y-1"
          >
            <div class="px-2.5 py-1 text-[10px] font-mono uppercase tracking-wider text-zinc-400">
              Switch Active Persona
            </div>
            <button
              v-for="p in personas"
              :key="p.id"
              @click="
                emit('select-persona', p.id);
                personaPopoverOpen = false;
              "
              class="w-full px-2.5 py-2 rounded-xl text-left text-xs flex items-center justify-between transition"
              :class="
                p.id === activePersona.id
                  ? 'bg-violet-500/20 text-violet-200 border border-violet-500/30'
                  : 'hover:bg-white/[0.06] text-zinc-300'
              "
            >
              <div class="truncate">
                <div class="font-semibold truncate">{{ p.name }}</div>
                <div class="text-[10px] text-zinc-400 truncate">{{ p.pronouns }} · {{ p.tagline }}</div>
              </div>
              <Check v-if="p.id === activePersona.id" class="w-3.5 h-3.5 text-violet-400 shrink-0" />
            </button>
            <div class="pt-1 border-t border-white/[0.08]">
              <button
                @click="
                  personaPopoverOpen = false;
                  emit('open-persona-manager');
                "
                class="w-full py-1.5 px-2.5 rounded-xl text-xs text-sky-300 hover:bg-sky-500/10 flex items-center justify-center gap-1.5 font-medium transition"
              >
                <Plus class="w-3.5 h-3.5" /> Manage All Personas
              </button>
            </div>
          </div>
        </div>

        <!-- Context Budget Gauge Pill -->
        <div
          class="hidden sm:flex h-8 px-3 rounded-full bg-white/[0.03] border border-white/[0.08] items-center gap-2 text-[11px] font-mono text-zinc-300"
          title="Active Context Window Utilization"
        >
          <span>{{ contextUsedTokens.toLocaleString() }} / {{ contextMaxTokens.toLocaleString() }}</span>
          <span class="px-1.5 py-0.5 rounded-full text-[10px] font-semibold border" :class="contextBadgeClasses">
            {{ contextPercent }}%
          </span>
        </div>

        <!-- Memory & Wardrobe Inspector Drawer Toggle -->
        <button
          @click="rightInspectorDrawerOpen = !rightInspectorDrawerOpen"
          class="p-2 rounded-full border transition"
          :class="
            rightInspectorDrawerOpen
              ? 'bg-violet-500/20 border-violet-500/40 text-violet-200'
              : 'bg-white/[0.04] hover:bg-white/[0.08] border-white/[0.08] text-zinc-300'
          "
          title="Toggle Letta Memory & Live Wardrobe Inspector"
        >
          <SlidersHorizontal class="w-4 h-4" />
        </button>
      </div>
    </header>

    <!-- 2. IMMERSIVE MESSAGE STREAM (Full-bleed behind frosted header & bottom dock) -->
    <main
      ref="scrollContainerRef"
      @scroll="onMessageStreamScroll"
      :style="{ paddingBottom: `${dockHeightPx + 36}px` }"
      class="relative z-10 flex-1 overflow-y-auto px-4 sm:px-8 pt-6 space-y-6 scroll-smooth custom-scrollbar select-text"
    >
      <div class="max-w-3xl mx-auto space-y-6">
        <article
          v-for="turn in turns"
          :key="turn.turnIndex"
          class="group relative transition-all"
          :class="turn.role === 'user' ? 'flex flex-col items-end' : 'flex flex-col items-start'"
        >
          <!-- USER MESSAGE BUBBLE -->
          <div
            v-if="turn.role === 'user'"
            class="w-full sm:max-w-[85%] rounded-2xl bg-white/[0.035] backdrop-blur-md border border-white/[0.07] px-5 py-4 shadow-lg"
          >
            <div class="flex items-center justify-between gap-3 mb-2">
              <span class="text-xs font-semibold text-sky-300/90">{{ turn.speakerName }}</span>
              <div class="flex items-center gap-1 opacity-0 group-hover:opacity-100 focus-within:opacity-100 transition-opacity">
                <button
                  @click="beginEdit(turn)"
                  class="p-1 rounded-lg hover:bg-white/[0.08] text-zinc-400 hover:text-zinc-100"
                  title="Edit Message"
                >
                  <Edit3 class="w-3.5 h-3.5" />
                </button>
                <button
                  @click="emit('delete-turn', turn.turnIndex)"
                  class="p-1 rounded-lg hover:bg-rose-500/15 text-zinc-400 hover:text-rose-300"
                  title="Delete Turn"
                >
                  <Trash2 class="w-3.5 h-3.5" />
                </button>
              </div>
            </div>

            <!-- Inline Edit Mode -->
            <div v-if="editingTurnIndex === turn.turnIndex" class="space-y-2">
              <textarea
                v-model="editBuffer"
                rows="3"
                class="w-full p-2.5 rounded-xl bg-black/50 border border-sky-500/40 text-sm text-zinc-100 focus:outline-none"
              />
              <div class="flex justify-end gap-2 text-xs">
                <button @click="editingTurnIndex = null" class="px-2.5 py-1 rounded-lg bg-white/5 text-zinc-400">
                  Cancel
                </button>
                <button
                  @click="commitEdit(turn.turnIndex)"
                  class="px-3 py-1 rounded-lg bg-sky-600 text-white font-medium"
                >
                  Save
                </button>
              </div>
            </div>

            <!-- Zero-Flicker Semantic Prose -->
            <div v-else class="space-y-2.5 text-[15px] leading-[1.7] text-zinc-200">
              <template
                v-for="para in tokenizeSemanticProse(turn.swipes[turn.activeSwipeIndex]?.proseText || '', false)"
                :key="para.id"
              >
                <div
                  v-if="para.isOocBanner"
                  class="px-3 py-1.5 rounded-xl bg-amber-500/10 border border-amber-500/25 font-mono text-xs text-amber-200"
                >
                  {{ para.spans[0]?.text }}
                </div>
                <p v-else>
                  <template v-for="span in para.spans" :key="span.key">
                    <span
                      v-if="span.kind === 'dialogue'"
                      class="text-white font-medium bg-sky-500/[0.12] px-1 py-0.5 rounded"
                    >{{ span.text }}</span>
                    <em v-else-if="span.kind === 'action'" class="text-zinc-300/85 italic font-serif">{{ span.text }}</em>
                    <span
                      v-else-if="span.kind === 'ooc'"
                      class="font-mono text-xs text-amber-300 bg-amber-500/10 px-1.5 py-0.5 rounded"
                    >{{ span.text }}</span>
                    <span v-else>{{ span.text }}</span>
                  </template>
                </p>
              </template>
            </div>
          </div>

          <!-- ASSISTANT FROSTED CARD -->
          <div
            v-else
            class="w-full rounded-3xl bg-zinc-900/50 backdrop-blur-md border border-white/[0.07] p-6 shadow-[0_12px_32px_rgba(0,0,0,0.45)]"
          >
            <!-- Assistant Header Row -->
            <div class="flex items-center justify-between gap-2 mb-3.5">
              <div class="flex items-center gap-2.5">
                <img :src="turn.avatarUrl" class="w-7 h-7 rounded-full object-cover ring-1 ring-white/15" />
                <span class="text-xs font-semibold text-violet-300">{{ turn.speakerName }}</span>

                <!-- Collapsible Subtext / Inner Monologue Pill -->
                <button
                  v-if="turn.swipes[turn.activeSwipeIndex]?.thoughtText"
                  @click="expandedThoughts[turn.turnIndex] = !expandedThoughts[turn.turnIndex]"
                  class="ml-1 px-2.5 py-0.5 rounded-full bg-violet-500/10 hover:bg-violet-500/20 border border-violet-500/25 text-[11px] text-violet-300 flex items-center gap-1 transition"
                >
                  <Brain class="w-3 h-3" />
                  <span>Subtext</span>
                </button>
              </div>

              <!-- Per-Turn Swipe Switcher & Hover Actions -->
              <div class="flex items-center gap-1.5">
                <div
                  v-if="turn.swipes.length > 1"
                  class="flex items-center gap-0.5 bg-black/40 border border-white/[0.08] rounded-full px-2 py-0.5 text-[11px] font-mono text-zinc-300"
                >
                  <button
                    @click="stepSwipe(turn, -1)"
                    :disabled="isGenerating || turn.activeSwipeIndex === 0"
                    class="p-0.5 hover:text-white disabled:opacity-30"
                  >
                    <ChevronLeft class="w-3 h-3" />
                  </button>
                  <span class="px-1">{{ turn.activeSwipeIndex + 1 }} / {{ turn.swipes.length }}</span>
                  <button
                    @click="stepSwipe(turn, 1)"
                    :disabled="isGenerating"
                    class="p-0.5 hover:text-white disabled:opacity-30"
                  >
                    <ChevronRight class="w-3 h-3" />
                  </button>
                </div>

                <div class="flex items-center gap-0.5 opacity-0 group-hover:opacity-100 focus-within:opacity-100 transition-opacity">
                  <button
                    @click="beginEdit(turn)"
                    class="p-1.5 rounded-full hover:bg-white/[0.08] text-zinc-400 hover:text-zinc-100"
                    title="Edit Reply"
                  >
                    <Edit3 class="w-3.5 h-3.5" />
                  </button>
                  <button
                    @click="emit('fork-turn', turn.turnIndex)"
                    class="p-1.5 rounded-full hover:bg-white/[0.08] text-zinc-400 hover:text-violet-300"
                    title="Branch New Timeline From Here"
                  >
                    <GitFork class="w-3.5 h-3.5" />
                  </button>
                  <button
                    @click="emit('delete-turn', turn.turnIndex)"
                    class="p-1.5 rounded-full hover:bg-rose-500/15 text-zinc-400 hover:text-rose-300"
                    title="Delete Turn"
                  >
                    <Trash2 class="w-3.5 h-3.5" />
                  </button>
                </div>
              </div>
            </div>

            <!-- Expanded Inner Monologue Container -->
            <div
              v-if="turn.swipes[turn.activeSwipeIndex]?.thoughtText && expandedThoughts[turn.turnIndex]"
              class="mb-4 p-3.5 rounded-2xl bg-black/45 border border-violet-500/25 shadow-[inset_0_0_20px_rgba(139,92,246,0.06)] text-xs font-mono text-zinc-300/90 italic whitespace-pre-wrap leading-relaxed"
            >
              {{ turn.swipes[turn.activeSwipeIndex]?.thoughtText?.replace(/@ATTIRE:[^\n\r]*/gi, '').trim() }}
            </div>

            <!-- Inline Edit Mode -->
            <div v-if="editingTurnIndex === turn.turnIndex" class="space-y-2.5">
              <textarea
                v-model="editBuffer"
                rows="6"
                class="w-full p-3 rounded-2xl bg-black/50 border border-violet-500/40 text-sm text-zinc-100 focus:outline-none leading-relaxed"
              />
              <div class="flex justify-end gap-2 text-xs">
                <button @click="editingTurnIndex = null" class="px-3 py-1.5 rounded-xl bg-white/5 text-zinc-400">
                  Cancel
                </button>
                <button
                  @click="commitEdit(turn.turnIndex)"
                  class="px-3.5 py-1.5 rounded-xl bg-violet-600 text-white font-medium"
                >
                  Save Changes
                </button>
              </div>
            </div>

            <!-- Unified Streaming & Persisted Semantic Prose Body -->
            <div v-else class="space-y-3.5 text-[15.5px] leading-[1.78] tracking-[0.01em] text-zinc-200">
              <template
                v-for="para in tokenizeSemanticProse(
                  turn.swipes[turn.activeSwipeIndex]?.proseText || '',
                  Boolean(turn.isStreaming)
                )"
                :key="para.id"
              >
                <div
                  v-if="para.isOocBanner"
                  class="px-3.5 py-2 rounded-xl bg-amber-500/10 border border-amber-500/25 font-mono text-xs text-amber-200"
                >
                  {{ para.spans[0]?.text }}
                </div>
                <p v-else>
                  <template v-for="span in para.spans" :key="span.key">
                    <span
                      v-if="span.kind === 'dialogue'"
                      class="text-white font-medium bg-violet-500/[0.11] border-b border-violet-400/25 px-1 py-0.5 rounded-sm"
                    >{{ span.text }}</span>
                    <em v-else-if="span.kind === 'action'" class="text-zinc-300/85 italic font-serif">{{ span.text }}</em>
                    <span
                      v-else-if="span.kind === 'ooc'"
                      class="font-mono text-xs text-amber-300 bg-amber-500/10 px-1.5 py-0.5 rounded"
                    >{{ span.text }}</span>
                    <span v-else>{{ span.text }}</span>
                  </template>
                </p>
              </template>
            </div>
          </div>
        </article>
      </div>
    </main>

    <!-- 3. FLOATING FROSTED-GLASS TEXT ENTRY DOCK (CENTERPIECE) -->
    <div
      class="pointer-events-none fixed inset-x-0 bottom-0 z-30 px-4 pb-5 pt-10 bg-gradient-to-t from-[#09090b] via-[#09090b]/85 to-transparent"
    >
      <div class="max-w-3xl mx-auto flex flex-col items-center gap-2.5">
        <!-- Smart Auto-Scroll Re-Anchor Pill -->
        <button
          v-if="!isAutoScrollLocked"
          @click="scrollToBottom('smooth')"
          class="pointer-events-auto px-3.5 py-1.5 rounded-full bg-zinc-900/80 backdrop-blur-xl border border-white/[0.12] shadow-lg text-xs text-zinc-200 hover:text-white flex items-center gap-1.5 transition"
        >
          <ArrowDown class="w-3.5 h-3.5 text-violet-400" />
          <span>Jump to latest</span>
        </button>

        <!-- Detached Obsidian Frost Island -->
        <section
          ref="dockIslandRef"
          class="pointer-events-auto w-full rounded-[26px] bg-zinc-900/45 backdrop-blur-2xl border border-white/[0.11] shadow-[0_16px_40px_rgba(0,0,0,0.65),inset_0_1px_0_0_rgba(255,255,255,0.14)] p-3 transition-all"
        >
          <!-- Integrated Micro-Action Ribbon -->
          <div class="flex items-center justify-between gap-2 px-1.5 pb-2 mb-2 border-b border-white/[0.07] text-xs">
            <!-- Left Quick-Syntax & Flow Chips -->
            <div class="flex items-center gap-1.5 flex-wrap">
              <button
                @click="insertQuickChip('*', '*')"
                class="px-2.5 py-1 rounded-full bg-white/[0.05] hover:bg-white/[0.1] border border-white/[0.05] text-zinc-300 hover:text-white flex items-center gap-1 transition"
              >
                <Sparkles class="w-3 h-3 text-violet-400" /> *Action*
              </button>
              <button
                @click="insertQuickChip('(OOC: ', ')')"
                class="px-2.5 py-1 rounded-full bg-white/[0.05] hover:bg-white/[0.1] border border-white/[0.05] text-zinc-300 hover:text-white flex items-center gap-1 transition"
              >
                <MessageSquarePlus class="w-3 h-3 text-amber-400" /> (OOC:)
              </button>
              <button
                @click="emit('continue-generation')"
                :disabled="isGenerating"
                class="px-2.5 py-1 rounded-full bg-white/[0.05] hover:bg-white/[0.1] disabled:opacity-35 border border-white/[0.05] text-zinc-300 hover:text-white flex items-center gap-1 transition"
              >
                <FastForward class="w-3 h-3 text-emerald-400" /> Continue
              </button>
              <button
                @click="emit('regenerate-last')"
                :disabled="isGenerating || !latestAssistantTurn"
                class="px-2.5 py-1 rounded-full bg-white/[0.05] hover:bg-white/[0.1] disabled:opacity-35 border border-white/[0.05] text-zinc-300 hover:text-white flex items-center gap-1 transition"
              >
                <RotateCcw class="w-3 h-3 text-sky-400" /> Regenerate
              </button>
            </div>

            <!-- Right Telemetry (tok/s) & Latest Turn Swipe Carousel -->
            <div class="flex items-center gap-2 font-mono text-[11px] shrink-0">
              <span
                v-if="isGenerating"
                class="px-2 py-0.5 rounded-full bg-emerald-500/15 border border-emerald-500/30 text-emerald-300 flex items-center gap-1.5"
              >
                <span class="w-1.5 h-1.5 rounded-full bg-emerald-400 animate-ping" />
                {{ liveTokensPerSec.toFixed(1) }} tok/s
              </span>

              <div
                v-if="latestAssistantTurn"
                class="flex items-center gap-0.5 bg-black/45 border border-white/[0.08] rounded-full px-2 py-0.5 text-zinc-300"
                title="Swipe Latest Reply (Alt + Left / Right)"
              >
                <button
                  @click="stepSwipe(latestAssistantTurn, -1)"
                  :disabled="isGenerating || latestAssistantTurn.activeSwipeIndex === 0"
                  class="p-0.5 hover:text-white disabled:opacity-30"
                >
                  <ChevronLeft class="w-3.5 h-3.5" />
                </button>
                <span class="px-1 text-zinc-200">
                  {{ latestAssistantTurn.activeSwipeIndex + 1 }}/{{ latestAssistantTurn.swipes.length }}
                </span>
                <button
                  @click="stepSwipe(latestAssistantTurn, 1)"
                  :disabled="isGenerating"
                  class="p-0.5 hover:text-white disabled:opacity-30"
                >
                  <ChevronRight class="w-3.5 h-3.5" />
                </button>
              </div>
            </div>
          </div>

          <!-- Auto-Expanding Composer Row -->
          <div class="flex items-end gap-2.5 px-1">
            <textarea
              ref="composerTextareaRef"
              v-model="composerText"
              @input="resizeComposer"
              @keydown="handleComposerKeydown"
              rows="1"
              :placeholder="`Write as ${activePersona.name}... (Enter to send, Shift+Enter for newline)`"
              class="w-full min-h-[38px] max-h-[180px] bg-transparent text-sm text-zinc-100 placeholder-zinc-500 focus:outline-none resize-none py-2 px-1.5 leading-relaxed custom-scrollbar"
            />

            <button
              v-if="isGenerating"
              @click="emit('stop-generation')"
              class="h-9 px-4 rounded-2xl bg-rose-600/90 hover:bg-rose-500 text-white text-xs font-semibold flex items-center gap-1.5 shrink-0 shadow-[0_0_20px_rgba(225,29,72,0.4)] transition"
              title="Stop Generation (Esc)"
            >
              <Square class="w-3.5 h-3.5 fill-current" />
              <span>Stop</span>
            </button>

            <button
              v-else
              @click="submitMessage"
              :disabled="!composerText.trim()"
              class="h-9 px-4 rounded-2xl bg-violet-600 hover:bg-violet-500 disabled:opacity-30 text-white text-xs font-semibold flex items-center gap-1.5 shrink-0 shadow-[0_0_20px_rgba(124,58,237,0.35)] transition"
            >
              <Send class="w-3.5 h-3.5" />
              <span>Send</span>
            </button>
          </div>
        </section>
      </div>
    </div>

    <!-- 4. OFF-CANVAS LEFT DRAWER: CHAT TIMELINES & BRANCHES -->
    <div
      v-if="leftHistoryDrawerOpen"
      @click="leftHistoryDrawerOpen = false"
      class="fixed inset-0 z-40 bg-black/50 backdrop-blur-sm transition-opacity"
    />
    <aside
      class="fixed top-0 left-0 bottom-0 z-50 w-72 bg-zinc-950/85 backdrop-blur-2xl border-r border-white/[0.08] p-4 flex flex-col transition-transform duration-300 ease-out"
      :class="leftHistoryDrawerOpen ? 'translate-x-0' : '-translate-x-full'"
    >
      <div class="flex items-center justify-between pb-3 border-b border-white/[0.08]">
        <span class="text-xs font-semibold uppercase tracking-wider text-zinc-400">Saved Timelines</span>
        <button @click="leftHistoryDrawerOpen = false" class="p-1 rounded-lg hover:bg-white/10 text-zinc-400">
          <X class="w-4 h-4" />
        </button>
      </div>

      <button
        @click="
          emit('create-new-session');
          leftHistoryDrawerOpen = false;
        "
        class="mt-3 w-full py-2 px-3 rounded-xl bg-violet-600/20 hover:bg-violet-600/30 border border-violet-500/40 text-violet-200 text-xs font-semibold flex items-center justify-center gap-1.5 transition"
      >
        <Plus class="w-3.5 h-3.5" /> Start New Timeline
      </button>

      <div class="mt-3 flex-1 overflow-y-auto space-y-1.5 custom-scrollbar">
        <button
          v-for="s in sessions"
          :key="s.id"
          @click="
            emit('switch-session', s.id);
            leftHistoryDrawerOpen = false;
          "
          class="w-full p-2.5 rounded-xl text-left border transition"
          :class="
            s.isActive
              ? 'bg-white/[0.07] border-violet-500/40 text-zinc-100'
              : 'bg-transparent border-transparent hover:bg-white/[0.04] text-zinc-400'
          "
        >
          <div class="text-xs font-medium truncate">{{ s.title }}</div>
          <div class="text-[10px] font-mono text-zinc-500 mt-0.5">{{ s.turnCount }} turns · {{ s.updatedAt }}</div>
        </button>
      </div>
    </aside>

    <!-- 5. OFF-CANVAS RIGHT DRAWER: LETTA MEMORY & LIVE WARDROBE INSPECTOR -->
    <div
      v-if="rightInspectorDrawerOpen"
      @click="rightInspectorDrawerOpen = false"
      class="fixed inset-0 z-40 bg-black/50 backdrop-blur-sm transition-opacity"
    />
    <aside
      class="fixed top-0 right-0 bottom-0 z-50 w-80 sm:w-96 bg-zinc-950/85 backdrop-blur-2xl border-l border-white/[0.08] p-5 flex flex-col gap-5 overflow-y-auto custom-scrollbar transition-transform duration-300 ease-out"
      :class="rightInspectorDrawerOpen ? 'translate-x-0' : 'translate-x-full'"
    >
      <div class="flex items-center justify-between pb-3 border-b border-white/[0.08]">
        <div class="flex items-center gap-2">
          <Brain class="w-4 h-4 text-violet-400" />
          <h2 class="text-sm font-semibold text-zinc-100">Cognitive & Wardrobe State</h2>
        </div>
        <button @click="rightInspectorDrawerOpen = false" class="p-1 rounded-lg hover:bg-white/10 text-zinc-400">
          <X class="w-4 h-4" />
        </button>
      </div>

      <!-- Trust & Intimacy Card -->
      <div class="p-3.5 rounded-2xl bg-white/[0.03] border border-white/[0.07] space-y-2">
        <div class="flex items-center justify-between text-xs">
          <span class="text-zinc-400">Relationship Trust</span>
          <span class="font-mono font-semibold text-violet-300">{{ memory.trustScore }} / 100</span>
        </div>
        <div class="h-1.5 w-full bg-zinc-800 rounded-full overflow-hidden">
          <div
            class="h-full bg-gradient-to-r from-violet-500 to-fuchsia-500 transition-all duration-500"
            :style="{ width: `${((memory.trustScore + 100) / 200) * 100}%` }"
          />
        </div>
        <div class="flex items-center justify-between text-[11px] text-zinc-400 pt-1">
          <span>Stage: <strong class="text-zinc-200">{{ memory.intimacyStage }}</strong></span>
          <span>Mood: <strong class="text-zinc-200">{{ memory.currentMood }}</strong></span>
        </div>
      </div>

      <!-- Character Live Garment State Matrix -->
      <div class="p-3.5 rounded-2xl bg-white/[0.03] border border-white/[0.07] space-y-2.5">
        <div class="flex items-center justify-between">
          <span class="text-xs font-semibold text-zinc-200 flex items-center gap-1.5">
            <Shirt class="w-3.5 h-3.5 text-violet-400" /> {{ characterName }}'s Attire
          </span>
          <span class="text-[10px] text-zinc-500">Click to toggle</span>
        </div>

        <div class="flex flex-wrap gap-1.5">
          <button
            v-for="item in memory.characterGarments"
            :key="item.id"
            @click="emit('toggle-garment-status', { actor: 'char', garmentId: item.id })"
            class="px-2.5 py-1 rounded-lg text-xs border transition text-left"
            :class="
              item.status === 'removed'
                ? 'bg-rose-500/10 border-rose-500/25 text-rose-300/70 line-through'
                : item.status === 'displaced' || item.status === 'damaged'
                  ? 'bg-amber-500/15 border-amber-500/35 text-amber-200'
                  : 'bg-violet-500/15 border-violet-500/30 text-violet-200'
            "
          >
            {{ item.name }}
          </button>
        </div>
      </div>

      <!-- User Live Garment State Matrix -->
      <div class="p-3.5 rounded-2xl bg-white/[0.03] border border-white/[0.07] space-y-2.5">
        <span class="text-xs font-semibold text-zinc-200 flex items-center gap-1.5">
          <Shirt class="w-3.5 h-3.5 text-sky-400" /> {{ activePersona.name }}'s Attire
        </span>
        <div class="flex flex-wrap gap-1.5">
          <button
            v-for="item in memory.userGarments"
            :key="item.id"
            @click="emit('toggle-garment-status', { actor: 'user', garmentId: item.id })"
            class="px-2.5 py-1 rounded-lg text-xs border transition"
            :class="
              item.status === 'removed'
                ? 'bg-rose-500/10 border-rose-500/25 text-rose-300/70 line-through'
                : 'bg-sky-500/15 border-sky-500/30 text-sky-200'
            "
          >
            {{ item.name }}
          </button>
        </div>
      </div>

      <!-- Hidden Agenda -->
      <div class="p-3.5 rounded-2xl bg-white/[0.03] border border-white/[0.07] space-y-1.5">
        <span class="text-[11px] font-mono uppercase tracking-wider text-zinc-400 flex items-center gap-1.5">
          <ShieldAlert class="w-3.5 h-3.5 text-amber-400" /> Unspoken Character Agenda
        </span>
        <p class="text-xs text-zinc-300 italic leading-relaxed">
          {{ memory.hiddenGoal || 'Observing and reacting organically.' }}
        </p>
      </div>
    </aside>
  </div>
</template>

<style scoped>
.custom-scrollbar::-webkit-scrollbar {
  width: 5px;
  height: 5px;
}
.custom-scrollbar::-webkit-scrollbar-track {
  background: transparent;
}
.custom-scrollbar::-webkit-scrollbar-thumb {
  background: rgba(255, 255, 255, 0.12);
  border-radius: 9999px;
}
.custom-scrollbar::-webkit-scrollbar-thumb:hover {
  background: rgba(255, 255, 255, 0.24);
}
</style>
