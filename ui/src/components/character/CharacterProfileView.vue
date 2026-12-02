<script setup lang="ts">
import { ref, computed } from 'vue';
import {
  ArrowLeft,
  User,
  Flame,
  Sparkles,
  MessageSquare,
  Plus,
  Copy,
  Trash2,
  BookOpen,
  Brain,
  BookMarked,
  History,
  FileText,
  ChevronLeft,
  ChevronRight,
} from 'lucide-vue-next';
import VisualScannerPanel, { type CharacterVisualModel } from './VisualScannerPanel.vue';
import ProseRenderer from '../chat/ProseRenderer.vue';
import { sanitizeCardHtml } from '../../utils/htmlSanitizer';
import type {
  CharacterCard,
  ChatSessionSummary,
  Lorebook,
  ThemeDefinition,
} from '../../types/roleplay';

const props = defineProps<{
  currentTheme: ThemeDefinition;
  viewingCard: CharacterCard | null;
  viewingCardId: string;
  avatarUrl: string;
  swipes: string[];
  sessions: ChatSessionSummary[];
  allLorebooks: Lorebook[];
  attachedLorebooks: Lorebook[];
  visualModel: CharacterVisualModel;
  activeModelId: string;
  availableModels: string[];
  resolvedDialogueColor: string;
  resolvedActionColor: string;
}>();

const emit = defineEmits<{
  (e: 'back'): void;
  (e: 'start-chat'): void;
  (e: 'start-new-chat'): void;
  (e: 'start-chat-greeting', swipeIndex: number): void;
  (e: 'edit-sheet'): void;
  (e: 'copy-json'): void;
  (e: 'delete-card'): void;
  (e: 'resume-session', s: ChatSessionSummary): void;
  (e: 'open-lorebook-manager', bookId?: string): void;
  (e: 'attach-lorebook', lorebookId: string): void;
  (e: 'detach-lorebook', lorebookId: string): void;
  (e: 'update:visualModel', val: CharacterVisualModel): void;
  (e: 'visual-saved', val: CharacterVisualModel): void;
}>();

const cardPageTab = ref<'about' | 'greetings' | 'personality' | 'appearance' | 'lorebook' | 'chats'>('about');
const swipeIndex = ref(0);
const selectedLorebookToAttach = ref('');

const cardTokenEstimate = computed(() => {
  const c = props.viewingCard;
  if (!c) return 0;
  const text = `${c.name} ${c.description} ${c.personality} ${c.scenario} ${c.first_mes} ${c.mes_example || ''}`;
  return Math.round(text.length / 3.8);
});

const cardTagline = computed(() => {
  const card = props.viewingCard;
  if (!card) return '';
  const desc = (card.description || '').trim();
  if (desc) {
    const clean = desc.replace(/!\[.*?\]\(.*?\)/g, '').replace(/\[.*?\]\(.*?\)/g, '').replace(/<[^>]+>/g, '').trim();
    const firstPara = clean.split(/\n\s*\n/)[0].trim();
    if (firstPara.length > 5 && firstPara.length < 280) return firstPara;
  }
  if (card.scenario && card.scenario.trim().length > 5 && card.scenario.trim().length < 280) {
    return card.scenario.trim();
  }
  if (card.appearance && card.appearance.trim()) return card.appearance.trim();
  return 'Offline Roleplay Character with hierarchical memory & dynamic wardrobe tracking.';
});

const safeDescriptionHtml = computed(() => {
  const card = props.viewingCard;
  if (!card) return '';
  const rawHtml = card.extensions?.description_html;
  if (rawHtml && rawHtml.trim()) return sanitizeCardHtml(rawHtml);
  const desc = card.description || '';
  if (desc.includes('<') && desc.includes('>')) return sanitizeCardHtml(desc);
  return desc
    .split(/\n\s*\n/)
    .map((p) => `<p class="mb-3">${p.trim().replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/\n/g, '<br/>')}</p>`)
    .join('');
});

function formatRelativeTime(ts: number): string {
  if (!ts) return '';
  const diffSec = Math.floor((Date.now() - ts) / 1000);
  if (diffSec < 60) return 'Just now';
  const diffMin = Math.floor(diffSec / 60);
  if (diffMin < 60) return `${diffMin}m ago`;
  const diffHours = Math.floor(diffMin / 60);
  if (diffHours < 24) return `${diffHours}h ago`;
  return new Date(ts).toLocaleDateString(undefined, { month: 'short', day: 'numeric' });
}
</script>

<template>
  <div
    class="flex-1 overflow-y-auto p-6 lg:p-8 space-y-6 custom-scrollbar transition-colors"
    :style="{ backgroundColor: currentTheme.bgMain }"
  >
    <div v-if="viewingCard" class="max-w-5xl mx-auto space-y-6 pb-20">
      <!-- Breadcrumb -->
      <div class="flex items-center justify-between">
        <button
          type="button"
          @click="emit('back')"
          class="flex items-center gap-2 px-3.5 py-1.5 rounded-xl bg-[#18191d] hover:bg-[#22242a] text-xs font-semibold text-gray-300 hover:text-white border border-[#2b2d35] transition-all shadow-sm group"
        >
          <ArrowLeft class="w-4 h-4 text-pink-400 group-hover:-translate-x-0.5 transition-transform" />
          <span>Back to Explore</span>
        </button>

        <div class="text-xs text-gray-500 font-mono">
          Explore &bull; Character Profile &bull; {{ viewingCard.name }}
        </div>
      </div>

      <!-- Hero Showcase -->
      <div class="bg-[#16171a] border border-[#26282e] rounded-3xl p-6 lg:p-8 shadow-2xl relative overflow-hidden flex flex-col md:flex-row gap-8">
        <div class="absolute -top-32 -right-32 w-96 h-96 bg-pink-600/10 rounded-full blur-3xl pointer-events-none"></div>

        <!-- Portrait -->
        <div class="flex flex-col items-center flex-shrink-0 space-y-3">
          <div class="relative w-56 h-72 md:w-64 md:h-80 rounded-2xl overflow-hidden border-2 border-pink-500/40 shadow-2xl bg-[#0d0e10]">
            <img v-if="avatarUrl" :src="avatarUrl" :alt="viewingCard.name" class="w-full h-full object-cover object-top" />
            <div v-else class="absolute inset-0 flex items-center justify-center bg-[#111215] text-gray-500">
              <User class="w-16 h-16 text-pink-400/50" />
            </div>
            <div class="absolute top-2.5 left-2.5">
              <span class="px-2.5 py-0.5 rounded-full bg-pink-600/90 text-white font-bold text-[10px] tracking-wide shadow-md border border-pink-400/40 flex items-center gap-1">
                <Flame class="w-3 h-3 fill-white" />
                <span>TavernCard V2</span>
              </span>
            </div>
          </div>

          <div class="flex flex-wrap items-center justify-center gap-1.5 text-xs text-gray-400">
            <span class="px-2.5 py-1 rounded-lg bg-[#1e2025] border border-[#2b2d35] text-[11px] font-mono text-pink-300">
              ~{{ cardTokenEstimate }} tokens
            </span>
            <span class="px-2.5 py-1 rounded-lg bg-[#1e2025] border border-[#2b2d35] text-[11px] font-mono text-gray-300">
              {{ swipes.length }} {{ swipes.length === 1 ? 'Greeting' : 'Greetings' }}
            </span>
          </div>
        </div>

        <!-- Info & Actions -->
        <div class="flex-1 flex flex-col justify-between space-y-5">
          <div class="space-y-3">
            <h1 class="text-3xl md:text-4xl font-extrabold text-white tracking-wide">{{ viewingCard.name }}</h1>

            <div class="flex items-center gap-2 text-xs">
              <div class="w-5 h-5 rounded-full bg-pink-600/20 border border-pink-500/40 flex items-center justify-center text-pink-400 font-bold text-[10px]">
                @
              </div>
              <span class="text-gray-400 font-medium">Created by</span>
              <span class="text-pink-400 font-mono font-semibold">@{{ viewingCard.extensions?.creator || 'Creator' }}</span>
            </div>

            <div v-if="viewingCard.tags && viewingCard.tags.length > 0" class="flex flex-wrap gap-1.5 pt-1">
              <span
                v-for="tg in viewingCard.tags"
                :key="tg"
                class="px-2.5 py-1 rounded-lg bg-[#1e2025] text-pink-200 border border-pink-500/20 text-xs font-medium"
              >
                #{{ tg }}
              </span>
            </div>

            <p class="text-xs text-gray-300 leading-relaxed italic border-l-2 border-pink-500/50 pl-3 py-0.5 select-text">
              {{ cardTagline }}
            </p>

            <div v-if="viewingCard.appearance || viewingCard.clothing" class="space-y-1.5 pt-1">
              <div
                v-if="viewingCard.appearance"
                class="flex items-start gap-2 text-xs text-pink-200 bg-pink-500/10 border border-pink-500/30 rounded-xl px-3 py-2 shadow-sm select-text"
              >
                <Sparkles class="w-3.5 h-3.5 text-pink-400 flex-shrink-0 mt-0.5" />
                <div>
                  <span class="font-bold text-pink-300">Physical Looks: </span>
                  <span class="text-gray-200 leading-relaxed">{{ viewingCard.appearance }}</span>
                </div>
              </div>
              <div
                v-if="viewingCard.clothing"
                class="flex items-start gap-2 text-xs text-purple-200 bg-purple-500/10 border border-purple-500/30 rounded-xl px-3 py-2 shadow-sm select-text"
              >
                <span class="font-bold text-purple-300">Default Attire: </span>
                <span class="text-gray-200 leading-relaxed">{{ viewingCard.clothing }}</span>
              </div>
            </div>
          </div>

          <!-- Primary CTAs -->
          <div class="space-y-2.5 pt-4 border-t border-[#26282e]">
            <div class="flex flex-wrap items-center gap-3">
              <button
                type="button"
                @click="emit('start-chat')"
                class="px-6 py-3 rounded-2xl bg-gradient-to-r from-pink-600 via-pink-500 to-purple-600 hover:from-pink-500 hover:to-purple-500 text-white font-bold text-sm shadow-xl transition-all hover:scale-[1.02] flex items-center gap-2.5"
              >
                <MessageSquare class="w-4 h-4 fill-white" />
                <span>Chat with {{ viewingCard.name }}</span>
              </button>

              <button
                type="button"
                @click="emit('start-new-chat')"
                class="px-4 py-3 rounded-2xl bg-[#202126] hover:bg-[#282a31] border border-[#2e3038] text-xs font-semibold text-gray-200 hover:text-white transition-all flex items-center gap-2"
              >
                <Plus class="w-4 h-4 text-pink-400" />
                <span>New Chat Timeline</span>
              </button>

              <button
                type="button"
                @click="emit('edit-sheet')"
                class="px-4 py-3 rounded-2xl bg-[#202126] hover:bg-[#282a31] border border-[#2e3038] text-xs font-semibold text-gray-200 hover:text-amber-300 transition-all flex items-center gap-2"
              >
                <Sparkles class="w-4 h-4 text-amber-400" />
                <span>Edit Sheet & Attire</span>
              </button>

              <button
                type="button"
                @click="emit('copy-json')"
                class="px-3.5 py-3 rounded-2xl bg-[#202126] hover:bg-[#282a31] border border-[#2e3038] text-xs font-medium text-gray-300 hover:text-white transition-all flex items-center gap-1.5"
              >
                <Copy class="w-3.5 h-3.5" />
                <span>Copy JSON</span>
              </button>

              <button
                type="button"
                @click="emit('delete-card')"
                class="px-3.5 py-3 rounded-2xl bg-red-950/30 hover:bg-red-900/50 border border-red-500/30 text-xs font-medium text-red-300 hover:text-white transition-all flex items-center gap-1.5"
              >
                <Trash2 class="w-3.5 h-3.5 text-red-400" />
                <span>Delete</span>
              </button>
            </div>
          </div>
        </div>
      </div>

      <!-- Profile Tabs -->
      <div class="flex items-center gap-2 border-b border-[#26282d] pb-3 text-xs overflow-x-auto custom-scrollbar select-none">
        <button
          type="button"
          @click="cardPageTab = 'about'"
          class="px-4 py-2 rounded-xl font-semibold flex items-center gap-2 transition-all flex-shrink-0"
          :class="
            cardPageTab === 'about'
              ? 'bg-pink-600/20 text-pink-300 border border-pink-500/50 shadow-sm'
              : 'text-gray-400 hover:text-white hover:bg-[#1a1b1e] border border-transparent'
          "
        >
          <BookOpen class="w-4 h-4" />
          <span>About & Description</span>
        </button>

        <button
          type="button"
          @click="cardPageTab = 'greetings'"
          class="px-4 py-2 rounded-xl font-semibold flex items-center gap-2 transition-all flex-shrink-0"
          :class="
            cardPageTab === 'greetings'
              ? 'bg-pink-600/20 text-pink-300 border border-pink-500/50 shadow-sm'
              : 'text-gray-400 hover:text-white hover:bg-[#1a1b1e] border border-transparent'
          "
        >
          <MessageSquare class="w-4 h-4" />
          <span>Opening Greetings ({{ swipes.length }})</span>
        </button>

        <button
          type="button"
          @click="cardPageTab = 'personality'"
          class="px-4 py-2 rounded-xl font-semibold flex items-center gap-2 transition-all flex-shrink-0"
          :class="
            cardPageTab === 'personality'
              ? 'bg-pink-600/20 text-pink-300 border border-pink-500/50 shadow-sm'
              : 'text-gray-400 hover:text-white hover:bg-[#1a1b1e] border border-transparent'
          "
        >
          <Brain class="w-4 h-4" />
          <span>Personality & Scenario</span>
        </button>

        <button
          type="button"
          @click="cardPageTab = 'appearance'"
          class="px-4 py-2 rounded-xl font-semibold flex items-center gap-2 transition-all flex-shrink-0"
          :class="
            cardPageTab === 'appearance'
              ? 'bg-pink-600/20 text-pink-300 border border-pink-500/50 shadow-sm'
              : 'text-gray-400 hover:text-white hover:bg-[#1a1b1e] border border-transparent'
          "
        >
          <Sparkles class="w-4 h-4" />
          <span>Appearance & Wardrobe</span>
        </button>

        <button
          type="button"
          @click="cardPageTab = 'lorebook'"
          class="px-4 py-2 rounded-xl font-semibold flex items-center gap-2 transition-all flex-shrink-0"
          :class="
            cardPageTab === 'lorebook'
              ? 'bg-pink-600/20 text-pink-300 border border-pink-500/50 shadow-sm'
              : 'text-gray-400 hover:text-white hover:bg-[#1a1b1e] border border-transparent'
          "
        >
          <BookMarked class="w-4 h-4 text-pink-400" />
          <span>Lorebooks</span>
          <span v-if="attachedLorebooks.length > 0" class="px-1.5 py-0.5 rounded-full bg-[#202126] text-pink-300 text-[10px] font-mono">
            {{ attachedLorebooks.length }}
          </span>
        </button>

        <button
          type="button"
          @click="cardPageTab = 'chats'"
          class="px-4 py-2 rounded-xl font-semibold flex items-center gap-2 transition-all flex-shrink-0"
          :class="
            cardPageTab === 'chats'
              ? 'bg-pink-600/20 text-pink-300 border border-pink-500/50 shadow-sm'
              : 'text-gray-400 hover:text-white hover:bg-[#1a1b1e] border border-transparent'
          "
        >
          <History class="w-4 h-4" />
          <span>Previous Chats ({{ sessions.length }})</span>
        </button>
      </div>

      <!-- TAB 1: ABOUT -->
      <div v-if="cardPageTab === 'about'" class="bg-[#16171a] border border-[#26282e] rounded-2xl p-6 lg:p-8 shadow-xl">
        <div class="flex items-center justify-between pb-4 mb-4 border-b border-[#26282d] text-xs text-gray-400">
          <span class="flex items-center gap-2 font-semibold text-gray-300">
            <FileText class="w-4 h-4 text-pink-400" />
            <span>Character Description & Formatting</span>
          </span>
        </div>
        <div class="rich-card-html select-text text-gray-200" v-html="safeDescriptionHtml"></div>
      </div>

      <!-- TAB 2: GREETINGS -->
      <div v-if="cardPageTab === 'greetings'" class="bg-[#16171a] border border-[#26282e] rounded-2xl p-6 shadow-xl space-y-4">
        <div class="flex items-center justify-between pb-3 border-b border-[#26282d]">
          <div class="flex items-center gap-2">
            <span class="text-xs font-bold text-white">Opening Greeting</span>
            <span class="text-[11px] px-2 py-0.5 rounded-full bg-pink-500/20 text-pink-300 font-mono font-semibold">
              Swipe {{ swipeIndex + 1 }} of {{ swipes.length }}
            </span>
          </div>
          <div v-if="swipes.length > 1" class="flex items-center gap-1.5">
            <button
              type="button"
              @click="swipeIndex = Math.max(0, swipeIndex - 1)"
              :disabled="swipeIndex === 0"
              class="p-1.5 rounded-lg bg-[#202126] hover:bg-[#282a30] text-gray-300 disabled:opacity-30 border border-[#2c2e33]"
            >
              <ChevronLeft class="w-3.5 h-3.5" />
            </button>
            <button
              type="button"
              @click="swipeIndex = Math.min(swipes.length - 1, swipeIndex + 1)"
              :disabled="swipeIndex >= swipes.length - 1"
              class="p-1.5 rounded-lg bg-[#202126] hover:bg-[#282a30] text-gray-300 disabled:opacity-30 border border-[#2c2e33]"
            >
              <ChevronRight class="w-3.5 h-3.5" />
            </button>
          </div>
        </div>

        <div class="bg-[#121316] p-4 rounded-xl border border-[#24262c]">
          <ProseRenderer
            :text="swipes[swipeIndex] || ''"
            :dialogueColor="resolvedDialogueColor"
            :actionColor="resolvedActionColor"
            :textMain="currentTheme.textMain"
          />
        </div>

        <div class="flex justify-end">
          <button
            type="button"
            @click="emit('start-chat-greeting', swipeIndex)"
            class="px-5 py-2 rounded-xl bg-pink-600 hover:bg-pink-500 text-white text-xs font-semibold shadow-md flex items-center gap-2"
          >
            <MessageSquare class="w-3.5 h-3.5" />
            <span>Start New Chat with This Greeting</span>
          </button>
        </div>
      </div>

      <!-- TAB 3: PERSONALITY & SCENARIO -->
      <div v-if="cardPageTab === 'personality'" class="space-y-4">
        <div class="bg-[#16171a] border border-[#26282e] rounded-2xl p-5 shadow-xl space-y-2">
          <h3 class="text-sm font-bold text-white">Personality</h3>
          <div class="bg-[#121316] p-4 rounded-xl border border-[#24262c] text-xs text-gray-300 whitespace-pre-wrap select-text leading-relaxed">
            {{ viewingCard.personality || 'No personality notes specified.' }}
          </div>
        </div>
        <div class="bg-[#16171a] border border-[#26282e] rounded-2xl p-5 shadow-xl space-y-2">
          <h3 class="text-sm font-bold text-white">Scenario</h3>
          <div class="bg-[#121316] p-4 rounded-xl border border-[#24262c] text-xs text-gray-300 whitespace-pre-wrap select-text leading-relaxed">
            {{ viewingCard.scenario || 'No scenario specified.' }}
          </div>
        </div>
        <div v-if="viewingCard.mes_example" class="bg-[#16171a] border border-[#26282e] rounded-2xl p-5 shadow-xl space-y-2">
          <h3 class="text-sm font-bold text-white">Example Dialogue</h3>
          <div class="bg-[#121316] p-4 rounded-xl border border-[#24262c]">
            <ProseRenderer
              :text="viewingCard.mes_example"
              :dialogueColor="resolvedDialogueColor"
              :actionColor="resolvedActionColor"
              :textMain="currentTheme.textMain"
              :fontSizePx="13"
            />
          </div>
        </div>
      </div>

      <!-- TAB 4: APPEARANCE & WARDROBE -->
      <div v-if="cardPageTab === 'appearance'">
        <VisualScannerPanel
          :modelValue="visualModel"
          :activeModelId="activeModelId"
          :availableModels="availableModels"
          @update:modelValue="emit('update:visualModel', $event)"
          @saved="emit('visual-saved', $event)"
        />
      </div>

      <!-- TAB 5: LOREBOOKS -->
      <div v-if="cardPageTab === 'lorebook'" class="bg-[#16171a] border border-[#26282e] rounded-2xl p-5 shadow-xl space-y-4 text-xs">
        <div class="flex flex-col sm:flex-row items-start sm:items-center justify-between gap-3 pb-3 border-b border-[#26282d]">
          <div>
            <h3 class="text-sm font-bold text-white flex items-center gap-2">
              <BookMarked class="w-4 h-4 text-pink-400" />
              <span>Attached World Info Lorebooks</span>
            </h3>
            <p class="text-[11px] text-gray-400 mt-0.5">
              Entries from attached lorebooks are dynamically scanned via CPU Aho-Corasick.
            </p>
          </div>
          <button
            type="button"
            @click="emit('open-lorebook-manager')"
            class="px-3.5 py-1.5 bg-[#202126] hover:bg-[#282a30] text-gray-200 border border-[#30333d] rounded-xl text-xs font-semibold flex items-center gap-1.5"
          >
            <BookOpen class="w-3.5 h-3.5 text-pink-400" />
            <span>Open Lorebook Manager</span>
          </button>
        </div>

        <div class="flex flex-col sm:flex-row items-center gap-2 bg-[#121316] p-3 rounded-xl border border-[#26282e]">
          <select
            v-model="selectedLorebookToAttach"
            class="flex-1 w-full bg-[#18191d] border border-[#2d303a] rounded-lg px-3 py-1.5 text-xs text-white outline-none"
          >
            <option value="" disabled>Choose a lorebook collection...</option>
            <option
              v-for="b in allLorebooks.filter((lb) => !attachedLorebooks.some((a) => a.id === lb.id))"
              :key="b.id"
              :value="b.id"
            >
              {{ b.name }} ({{ b.entry_count }} entries)
            </option>
          </select>
          <button
            type="button"
            :disabled="!selectedLorebookToAttach"
            @click="emit('attach-lorebook', selectedLorebookToAttach); selectedLorebookToAttach = ''"
            class="px-4 py-1.5 bg-pink-600 hover:bg-pink-500 disabled:opacity-40 text-white rounded-lg text-xs font-semibold"
          >
            Attach to Character
          </button>
        </div>

        <div v-if="attachedLorebooks.length === 0" class="py-8 text-center text-gray-400">
          No world lorebooks attached to this character yet.
        </div>
        <div v-else class="space-y-2.5">
          <div
            v-for="lb in attachedLorebooks"
            :key="lb.id"
            class="p-4 rounded-xl bg-[#121316] border border-[#26282e] flex items-center justify-between gap-4"
          >
            <div class="min-w-0 flex-1 space-y-1">
              <div class="flex items-center gap-2">
                <h4 class="text-xs font-bold text-white">{{ lb.name }}</h4>
                <span class="px-2 py-0.5 rounded-full bg-pink-500/20 text-pink-300 text-[10px] font-mono">
                  {{ lb.entry_count }} Entries
                </span>
              </div>
              <p class="text-[11px] text-gray-400 line-clamp-1">{{ lb.description || 'No description provided' }}</p>
            </div>
            <div class="flex items-center gap-2 flex-shrink-0">
              <button
                type="button"
                @click="emit('open-lorebook-manager', lb.id)"
                class="px-3 py-1.5 bg-[#1e2026] hover:bg-[#282a32] text-gray-300 rounded-lg text-xs border border-[#30333e]"
              >
                Edit Entries
              </button>
              <button
                type="button"
                @click="emit('detach-lorebook', lb.id)"
                class="px-3 py-1.5 bg-red-600/20 hover:bg-red-600 text-red-300 hover:text-white rounded-lg text-xs border border-red-500/30"
              >
                Detach
              </button>
            </div>
          </div>
        </div>
      </div>

      <!-- TAB 6: PREVIOUS CHATS -->
      <div v-if="cardPageTab === 'chats'" class="bg-[#16171a] border border-[#26282e] rounded-2xl p-5 shadow-xl space-y-3 text-xs">
        <div class="flex items-center justify-between pb-3 border-b border-[#26282d]">
          <div>
            <h3 class="text-sm font-bold text-white">Previous Chat Timelines</h3>
            <p class="text-[11px] text-gray-400 mt-0.5">Resume any previous conversation with {{ viewingCard.name }}</p>
          </div>
          <button
            type="button"
            @click="emit('start-new-chat')"
            class="px-4 py-2 bg-pink-600 hover:bg-pink-500 text-white font-semibold rounded-xl text-xs flex items-center gap-1.5"
          >
            <Plus class="w-3.5 h-3.5" />
            <span>Start New Chat</span>
          </button>
        </div>

        <div v-if="sessions.length === 0" class="py-8 text-center text-gray-500">
          No saved chat sessions for this character yet.
        </div>
        <div v-else class="space-y-2.5">
          <div
            v-for="s in sessions"
            :key="s.id"
            @click="emit('resume-session', s)"
            class="p-4 rounded-xl bg-[#121316] border border-[#25272e] hover:border-pink-500/50 hover:bg-[#18191e] transition-all cursor-pointer flex items-center justify-between group"
          >
            <div class="space-y-1 min-w-0 flex-1 pr-4">
              <div class="text-sm font-bold text-white group-hover:text-pink-300 truncate">{{ s.title }}</div>
              <div class="text-xs text-gray-400 line-clamp-1 italic font-serif">
                {{ s.last_message_preview || 'No messages yet' }}
              </div>
              <div class="text-[10px] text-gray-500 flex items-center gap-2 pt-0.5">
                <span>{{ s.message_count }} messages</span>
                <span>&bull;</span>
                <span>{{ formatRelativeTime(s.updated_at) }}</span>
              </div>
            </div>
            <button
              type="button"
              class="px-4 py-2 rounded-xl bg-pink-600/20 group-hover:bg-pink-600 text-pink-300 group-hover:text-white border border-pink-500/40 font-semibold text-xs flex items-center gap-1.5 flex-shrink-0"
            >
              <span>Resume</span>
              <ChevronRight class="w-3.5 h-3.5" />
            </button>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>
