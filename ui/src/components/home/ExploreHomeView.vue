<script setup lang="ts">
import {
  Search,
  X,
  LayoutGrid,
  Grid,
  Rows,
  Upload,
  Tag,
  Users,
  User,
  Flame,
  MessageSquare,
} from 'lucide-vue-next';
import type { CharacterSummary, HomeDensity, ThemeDefinition } from '../../types/roleplay';

defineProps<{
  currentTheme: ThemeDefinition;
  homeSearchQuery: string;
  homeDensity: HomeDensity;
  homeTags: string[];
  tagFilterState: Record<string, 'include' | 'exclude'>;
  activeTagFilterCount: number;
  filteredCharacters: CharacterSummary[];
  totalCharacterCount: number;
  getAvatar: (card: any) => string;
}>();

const emit = defineEmits<{
  (e: 'update:homeSearchQuery', val: string): void;
  (e: 'update:homeDensity', val: HomeDensity): void;
  (e: 'toggle-tag', tag: string): void;
  (e: 'clear-filters'): void;
  (e: 'open-import'): void;
  (e: 'open-character', bot: CharacterSummary): void;
  (e: 'quick-chat', bot: CharacterSummary): void;
  (e: 'card-hover-enter', bot: CharacterSummary, ev: MouseEvent): void;
  (e: 'card-hover-leave'): void;
}>();
</script>

<template>
  <div
    class="flex-1 flex flex-col overflow-hidden select-none transition-colors"
    :style="{ backgroundColor: currentTheme.bgMain }"
  >
    <!-- Top Search & Tag Filter Bar -->
    <div
      class="border-b px-6 py-4 space-y-3 flex-shrink-0 transition-colors"
      :style="{ backgroundColor: currentTheme.bgSidebar, borderColor: currentTheme.borderColor }"
    >
      <div class="flex flex-col sm:flex-row items-center gap-3 justify-between">
        <div class="relative flex-1 w-full max-w-2xl">
          <Search class="w-4 h-4 text-gray-400 absolute left-3.5 top-1/2 -translate-y-1/2 pointer-events-none" />
          <input
            :value="homeSearchQuery"
            @input="emit('update:homeSearchQuery', ($event.target as HTMLInputElement).value)"
            type="text"
            placeholder="Search bots by name, creator (@handle), tags, or description..."
            class="w-full bg-[#141517] border border-[#282a30] focus:border-pink-500/60 rounded-xl pl-10 pr-9 py-2.5 text-xs text-white placeholder-gray-500 outline-none select-text transition-all shadow-inner"
          />
          <button
            v-if="homeSearchQuery"
            type="button"
            @click="emit('update:homeSearchQuery', '')"
            aria-label="Clear search"
            class="absolute right-3 top-1/2 -translate-y-1/2 text-gray-400 hover:text-white p-0.5"
          >
            <X class="w-3.5 h-3.5" />
          </button>
        </div>

        <div class="flex items-center gap-2.5 self-end sm:self-auto flex-shrink-0">
          <!-- Tri-Density Switcher -->
          <div class="flex items-center bg-[#141517] border border-[#282a30] rounded-xl p-0.5 shadow-inner">
            <button
              type="button"
              @click="emit('update:homeDensity', 'comfortable')"
              class="px-2.5 py-1.5 rounded-lg text-xs font-medium flex items-center gap-1.5 transition-all"
              :class="homeDensity === 'comfortable' ? 'bg-pink-600 text-white shadow-sm' : 'text-gray-400 hover:text-white'"
              title="Comfortable Grid"
            >
              <LayoutGrid class="w-3.5 h-3.5" />
              <span class="hidden md:inline text-[11px]">Comfortable</span>
            </button>
            <button
              type="button"
              @click="emit('update:homeDensity', 'compact')"
              class="px-2.5 py-1.5 rounded-lg text-xs font-medium flex items-center gap-1.5 transition-all"
              :class="homeDensity === 'compact' ? 'bg-pink-600 text-white shadow-sm' : 'text-gray-400 hover:text-white'"
              title="Compact Poster Grid"
            >
              <Grid class="w-3.5 h-3.5" />
              <span class="hidden md:inline text-[11px]">Compact</span>
            </button>
            <button
              type="button"
              @click="emit('update:homeDensity', 'list')"
              class="px-2.5 py-1.5 rounded-lg text-xs font-medium flex items-center gap-1.5 transition-all"
              :class="homeDensity === 'list' ? 'bg-pink-600 text-white shadow-sm' : 'text-gray-400 hover:text-white'"
              title="Tactical List Rows"
            >
              <Rows class="w-3.5 h-3.5" />
              <span class="hidden md:inline text-[11px]">List</span>
            </button>
          </div>

          <button
            type="button"
            @click="emit('open-import')"
            class="px-4 py-2.5 bg-gradient-to-r from-pink-600 to-purple-600 hover:from-pink-500 hover:to-purple-500 text-white rounded-xl text-xs font-semibold flex items-center gap-2 shadow-lg transition-all hover:scale-[1.02]"
          >
            <Upload class="w-3.5 h-3.5" />
            <span>+ Import Bot</span>
          </button>
        </div>
      </div>

      <!-- 3-State Boolean Tags -->
      <div class="flex items-center gap-2 overflow-x-auto custom-scrollbar pb-1 text-xs select-none">
        <span class="text-[11px] text-gray-500 uppercase tracking-wider font-semibold mr-1 flex items-center gap-1 flex-shrink-0">
          <Tag class="w-3 h-3 text-pink-400" /> Tags:
        </span>
        <button
          type="button"
          @click="emit('clear-filters')"
          class="px-3 py-1 rounded-full text-xs font-medium transition-all flex-shrink-0"
          :class="
            activeTagFilterCount === 0
              ? 'bg-pink-600 text-white shadow-md font-semibold'
              : 'bg-[#18191d] text-gray-400 hover:text-white hover:bg-[#202126] border border-[#282a30]'
          "
        >
          All Bots
        </button>
        <button
          v-for="t in homeTags.filter((x) => x !== 'All')"
          :key="t"
          type="button"
          @click="emit('toggle-tag', t)"
          class="px-3 py-1 rounded-full text-xs font-medium transition-all flex items-center gap-1 flex-shrink-0"
          :class="
            tagFilterState[t] === 'include'
              ? 'bg-emerald-600 text-white shadow-md font-semibold border border-emerald-400/50'
              : tagFilterState[t] === 'exclude'
                ? 'bg-rose-600 text-white shadow-md font-semibold border border-rose-400/50'
                : 'bg-[#18191d] text-gray-400 hover:text-white hover:bg-[#202126] border border-[#282a30]'
          "
          title="Click to cycle: Neutral -> + Include (AND) -> - Exclude (NOT)"
        >
          <span v-if="tagFilterState[t] === 'include'" class="text-emerald-200 font-bold">+</span>
          <span v-else-if="tagFilterState[t] === 'exclude'" class="text-rose-200 font-bold">-</span>
          <span>#{{ t }}</span>
        </button>
      </div>

      <!-- Filter Count -->
      <div class="flex items-center justify-between text-[11px] text-gray-500 pt-1">
        <div class="flex items-center gap-2">
          <span>
            Showing <strong class="text-white">{{ filteredCharacters.length }}</strong> of {{ totalCharacterCount }} Characters
          </span>
          <span v-if="activeTagFilterCount > 0 || homeSearchQuery" class="text-pink-400 font-medium">
            &bull; {{ activeTagFilterCount }} Tag Filter(s) Active
          </span>
        </div>
        <button
          v-if="activeTagFilterCount > 0 || homeSearchQuery"
          type="button"
          @click="emit('clear-filters'); emit('update:homeSearchQuery', '')"
          class="text-pink-400 hover:text-pink-300 underline font-medium cursor-pointer"
        >
          Clear Filters
        </button>
      </div>
    </div>

    <!-- Scrollable Character Grid -->
    <div class="flex-1 overflow-y-auto p-6 custom-scrollbar">
      <!-- Empty State -->
      <div
        v-if="filteredCharacters.length === 0"
        class="flex flex-col items-center justify-center py-20 text-center space-y-3 max-w-md mx-auto"
      >
        <div class="w-16 h-16 rounded-2xl bg-pink-500/10 border border-pink-500/20 flex items-center justify-center text-pink-400">
          <Users class="w-8 h-8" />
        </div>
        <h3 class="text-base font-bold text-white">
          {{ homeSearchQuery || activeTagFilterCount > 0 ? 'No matching characters found' : 'No characters in library' }}
        </h3>
        <p class="text-xs text-gray-400 leading-relaxed">
          {{
            homeSearchQuery || activeTagFilterCount > 0
              ? 'Try searching with different keywords, or clear the active tag filters to see all bots.'
              : 'Import TavernCard V2 PNG/JSON files, direct card URLs, or paste JSON to start roleplaying.'
          }}
        </p>
        <div class="flex gap-2 pt-2">
          <button
            v-if="homeSearchQuery || activeTagFilterCount > 0"
            type="button"
            @click="emit('update:homeSearchQuery', ''); emit('clear-filters')"
            class="px-4 py-2 bg-[#202126] hover:bg-[#282a30] text-gray-200 rounded-xl text-xs font-semibold"
          >
            Reset Filters
          </button>
          <button
            type="button"
            @click="emit('open-import')"
            class="px-5 py-2 bg-pink-600 hover:bg-pink-500 text-white rounded-xl text-xs font-semibold shadow-md"
          >
            + Import Character
          </button>
        </div>
      </div>

      <!-- Tri-Density Layouts -->
      <div v-else>
        <!-- 1. COMFORTABLE -->
        <div
          v-if="homeDensity === 'comfortable'"
          class="grid grid-cols-1 sm:grid-cols-2 md:grid-cols-3 lg:grid-cols-4 xl:grid-cols-5 gap-5 pb-16"
        >
          <div
            v-for="bot in filteredCharacters"
            :key="bot.id"
            role="button"
            tabindex="0"
            @click="emit('open-character', bot)"
            @keydown.enter.prevent="emit('open-character', bot)"
            @mouseenter="emit('card-hover-enter', bot, $event)"
            @mouseleave="emit('card-hover-leave')"
            class="bg-[#16171a] border border-[#26282e] hover:border-pink-500/60 focus-visible:border-pink-400 rounded-2xl overflow-hidden shadow-lg transition-all duration-300 hover:-translate-y-1.5 hover:shadow-2xl flex flex-col cursor-pointer group relative outline-none"
          >
            <div class="relative w-full h-64 bg-[#0d0e10] overflow-hidden">
              <img
                v-if="getAvatar(bot)"
                :src="getAvatar(bot)"
                :alt="bot.name"
                class="w-full h-full object-cover object-top group-hover:scale-105 transition-transform duration-500"
              />
              <div v-else class="w-full h-full flex items-center justify-center bg-[#0d0e10] text-gray-500">
                <User class="w-16 h-16 text-pink-400/40" />
              </div>
              <div class="absolute inset-0 bg-gradient-to-t from-[#16171a] via-transparent to-black/20"></div>

              <div class="absolute top-2.5 left-2.5">
                <span class="px-2 py-0.5 rounded-full bg-pink-600/90 backdrop-blur-md text-white font-bold text-[10px] tracking-wide shadow-md flex items-center gap-1 border border-pink-400/40">
                  <Flame class="w-2.5 h-2.5 fill-white" />
                  <span>TavernCard V2</span>
                </span>
              </div>

              <div v-if="bot.alternate_greetings_count && bot.alternate_greetings_count > 1" class="absolute top-2.5 right-2.5">
                <span class="px-2 py-0.5 rounded-full bg-black/70 backdrop-blur-md text-pink-300 font-mono text-[10px] border border-white/10 shadow-sm">
                  {{ bot.alternate_greetings_count }} Swipes
                </span>
              </div>
            </div>

            <div class="p-4 flex-1 flex flex-col justify-between space-y-3">
              <div>
                <div class="flex items-center justify-between gap-2">
                  <h3 class="text-sm font-bold text-white group-hover:text-pink-300 transition-colors truncate">
                    {{ bot.name }}
                  </h3>
                  <span v-if="bot.creator" class="text-[11px] text-gray-500 font-mono truncate max-w-[100px]">
                    @{{ bot.creator }}
                  </span>
                </div>
                <p class="text-xs text-gray-400 line-clamp-2 mt-1 leading-relaxed">{{ bot.description }}</p>
              </div>

              <div class="flex flex-wrap gap-1.5 pt-1">
                <span
                  v-for="t in (bot.tags || []).slice(0, 3)"
                  :key="t"
                  class="text-[10px] px-2 py-0.5 rounded-md bg-[#202126] text-gray-300 font-medium border border-[#2b2d35]"
                >
                  #{{ t }}
                </span>
                <span
                  v-if="bot.tags && bot.tags.length > 3"
                  class="text-[10px] px-1.5 py-0.5 rounded-md bg-[#202126] text-gray-500"
                >
                  +{{ bot.tags.length - 3 }}
                </span>
              </div>
            </div>
          </div>
        </div>

        <!-- 2. COMPACT -->
        <div
          v-else-if="homeDensity === 'compact'"
          class="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-6 xl:grid-cols-8 gap-3.5 pb-16"
        >
          <div
            v-for="bot in filteredCharacters"
            :key="bot.id"
            role="button"
            tabindex="0"
            @click="emit('open-character', bot)"
            @keydown.enter.prevent="emit('open-character', bot)"
            @mouseenter="emit('card-hover-enter', bot, $event)"
            @mouseleave="emit('card-hover-leave')"
            class="bg-[#16171a] border border-[#26282e] hover:border-pink-500/60 rounded-xl overflow-hidden shadow-md transition-all duration-200 hover:-translate-y-1 flex flex-col cursor-pointer group relative aspect-[3/4]"
          >
            <img
              v-if="getAvatar(bot)"
              :src="getAvatar(bot)"
              :alt="bot.name"
              class="w-full h-full object-cover transition-transform duration-300 group-hover:scale-105"
            />
            <div v-else class="w-full h-full flex items-center justify-center bg-[#0d0e10] text-gray-500">
              <User class="w-12 h-12 text-pink-400/40" />
            </div>
            <div class="absolute inset-0 bg-gradient-to-t from-black/95 via-black/40 to-transparent flex flex-col justify-end p-2.5">
              <div class="flex items-center gap-1 mb-0.5">
                <span class="text-[9px] px-1 py-0.5 rounded bg-pink-500/80 text-white font-bold">18+</span>
                <span v-if="bot.tags && bot.tags[0]" class="text-[9px] text-pink-300 font-medium truncate">
                  #{{ bot.tags[0] }}
                </span>
              </div>
              <h4 class="text-xs font-bold text-white truncate drop-shadow">{{ bot.name }}</h4>
              <span v-if="bot.creator" class="text-[10px] text-gray-400 truncate">@{{ bot.creator }}</span>
            </div>
          </div>
        </div>

        <!-- 3. LIST -->
        <div v-else class="space-y-2 pb-16">
          <div
            v-for="bot in filteredCharacters"
            :key="bot.id"
            role="button"
            tabindex="0"
            @click="emit('open-character', bot)"
            @keydown.enter.prevent="emit('open-character', bot)"
            @mouseenter="emit('card-hover-enter', bot, $event)"
            @mouseleave="emit('card-hover-leave')"
            class="bg-[#16171a] border border-[#26282e] hover:border-pink-500/60 rounded-xl p-3 shadow-md transition-all hover:bg-[#1a1b1f] flex items-center justify-between gap-4 cursor-pointer group"
          >
            <div class="flex items-center gap-3.5 min-w-0 flex-1">
              <img
                v-if="getAvatar(bot)"
                :src="getAvatar(bot)"
                :alt="bot.name"
                class="w-12 h-12 rounded-lg object-cover flex-shrink-0 border border-[#2b2d35]"
              />
              <div v-else class="w-12 h-12 rounded-lg flex items-center justify-center bg-[#1d1f24] text-gray-500 border border-[#2b2d35] flex-shrink-0">
                <User class="w-6 h-6 text-pink-400/40" />
              </div>
              <div class="min-w-0 flex-1">
                <div class="flex items-center gap-2">
                  <h4 class="text-xs font-bold text-white group-hover:text-pink-300 transition-colors truncate">
                    {{ bot.name }}
                  </h4>
                  <span class="text-[9px] px-1.5 py-0.5 rounded bg-pink-500/20 text-pink-300 border border-pink-500/30 font-bold flex-shrink-0">
                    Card V2
                  </span>
                  <span v-if="bot.creator" class="text-[10px] text-gray-500 truncate flex-shrink-0">@{{ bot.creator }}</span>
                </div>
                <p class="text-[11px] text-gray-400 truncate mt-0.5">{{ bot.description }}</p>
              </div>
            </div>

            <div class="flex items-center gap-3 flex-shrink-0">
              <div class="hidden md:flex flex-wrap gap-1 max-w-[200px]">
                <span
                  v-for="t in (bot.tags || []).slice(0, 2)"
                  :key="t"
                  class="text-[10px] px-2 py-0.5 rounded bg-[#202126] text-gray-300 border border-[#2b2d35]"
                >
                  #{{ t }}
                </span>
              </div>
              <button
                type="button"
                @click.stop="emit('quick-chat', bot)"
                class="px-3.5 py-1.5 bg-pink-600 hover:bg-pink-500 text-white rounded-lg text-xs font-semibold flex items-center gap-1.5 shadow-sm"
              >
                <MessageSquare class="w-3.5 h-3.5" />
                <span>Chat</span>
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>
