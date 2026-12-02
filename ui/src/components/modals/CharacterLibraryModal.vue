<script setup lang="ts">
import { ref, computed } from 'vue';
import { Users, Plus, X, Search, Loader2, User, Trash2, Sparkles, Check, ChevronRight } from 'lucide-vue-next';
import type { CharacterSummary } from '../../types/roleplay';

const props = defineProps<{
  show: boolean;
  characters: CharacterSummary[];
  activeCharacterId: string;
  activeCharacterName: string;
  isLoading: boolean;
}>();

const emit = defineEmits<{
  (e: 'close'): void;
  (e: 'open-import'): void;
  (e: 'select-character', bot: CharacterSummary): void;
  (e: 'delete-character', bot: CharacterSummary, ev: Event): void;
  (e: 'edit-sheet', bot: CharacterSummary): void;
}>();

const searchQuery = ref('');

const filtered = computed(() => {
  const q = searchQuery.value.trim().toLowerCase();
  if (!q) return props.characters;
  return props.characters.filter(
    (c) =>
      c.name.toLowerCase().includes(q) ||
      (c.description || '').toLowerCase().includes(q) ||
      (c.tags || []).some((t) => t.toLowerCase().includes(q))
  );
});
</script>

<template>
  <div
    v-if="show"
    @click.self="emit('close')"
    @keydown.esc="emit('close')"
    role="dialog"
    aria-modal="true"
    aria-label="Character Library & Roster"
    class="fixed inset-0 bg-black/75 backdrop-blur-sm flex items-center justify-center z-50 p-4"
  >
    <div
      class="bg-[#18191d] border border-[#2c2e33] rounded-2xl w-full max-w-4xl p-6 shadow-2xl space-y-4 ui-fade-in flex flex-col max-h-[88vh]"
    >
      <div class="flex justify-between items-center pb-3 border-b border-[#26282d]">
        <div class="flex items-center gap-3">
          <div class="p-2.5 bg-pink-500/10 border border-pink-500/30 rounded-xl">
            <Users class="w-5 h-5 text-pink-400" />
          </div>
          <div>
            <h3 class="text-base font-bold text-white flex items-center gap-2">
              <span>Character Library & Roster</span>
              <span class="text-xs px-2.5 py-0.5 rounded-full bg-[#25272e] text-pink-300 font-mono font-medium border border-[#32353d]">
                {{ characters.length }} Available
              </span>
            </h3>
            <p class="text-[11px] text-gray-400 mt-0.5">Select any imported bot to switch and chat immediately</p>
          </div>
        </div>

        <div class="flex items-center gap-2">
          <button
            type="button"
            @click="emit('open-import')"
            class="px-3.5 py-1.5 bg-pink-600 hover:bg-pink-500 text-white rounded-xl text-xs font-semibold flex items-center gap-1.5 shadow-md transition-all"
          >
            <Plus class="w-3.5 h-3.5" />
            <span>Import Bot</span>
          </button>
          <button
            type="button"
            @click="emit('close')"
            aria-label="Close Character Library"
            class="text-gray-400 hover:text-white p-1"
          >
            <X class="w-4 h-4" />
          </button>
        </div>
      </div>

      <div class="relative">
        <Search class="w-4 h-4 text-gray-400 absolute left-3.5 top-1/2 -translate-y-1/2" />
        <input
          v-model="searchQuery"
          placeholder="Search saved characters by name, description, or tags..."
          class="w-full bg-[#121316] border border-[#2c2e33] focus:border-pink-500/60 rounded-xl pl-10 pr-12 py-2.5 text-xs text-white placeholder-gray-500 outline-none select-text"
        />
        <button
          v-if="searchQuery"
          type="button"
          @click="searchQuery = ''"
          class="absolute right-3.5 top-1/2 -translate-y-1/2 text-gray-400 hover:text-white text-xs px-1.5 py-0.5 rounded hover:bg-[#25272e]"
        >
          Clear
        </button>
      </div>

      <div class="flex-1 overflow-y-auto pr-1 custom-scrollbar min-h-[300px]">
        <div v-if="isLoading" class="flex flex-col items-center justify-center py-16 text-gray-400 space-y-2">
          <Loader2 class="w-6 h-6 animate-spin text-pink-400" />
          <span class="text-xs">Loading character roster...</span>
        </div>

        <div v-else-if="filtered.length === 0" class="flex flex-col items-center justify-center py-16 text-center space-y-3">
          <Users class="w-12 h-12 text-gray-600" />
          <div class="text-sm font-semibold text-gray-300">
            {{ searchQuery ? 'No characters match your search' : 'No characters saved yet' }}
          </div>
          <button
            type="button"
            @click="emit('open-import')"
            class="px-4 py-2 bg-pink-600 hover:bg-pink-500 text-white rounded-xl text-xs font-semibold shadow-md"
          >
            + Import Character Now
          </button>
        </div>

        <div v-else class="grid grid-cols-1 md:grid-cols-2 gap-3.5 pb-2">
          <div
            v-for="bot in filtered"
            :key="bot.id"
            class="bg-[#141517] border rounded-xl p-3.5 flex gap-3.5 transition-all group relative hover:border-pink-500/50 hover:bg-[#18191d]"
            :class="
              activeCharacterId === bot.id || activeCharacterName === bot.name
                ? 'border-pink-500/60 shadow-lg bg-[#16171a]'
                : 'border-[#26282e]'
            "
          >
            <div class="relative flex-shrink-0 w-24 h-28 rounded-lg overflow-hidden border border-[#2a2c33] bg-[#0f1012]">
              <img
                v-if="bot.avatar_url"
                :src="bot.avatar_url"
                :alt="bot.name"
                class="w-full h-full object-cover group-hover:scale-105 transition-transform duration-300"
              />
              <div v-else class="w-full h-full flex items-center justify-center bg-[#1d1f24] text-gray-500">
                <User class="w-8 h-8" />
              </div>
              <div
                v-if="activeCharacterId === bot.id || activeCharacterName === bot.name"
                class="absolute top-1 left-1 px-1.5 py-0.5 rounded bg-emerald-500/90 text-white font-bold text-[9px] shadow-sm"
              >
                ACTIVE
              </div>
            </div>

            <div class="flex-1 flex flex-col justify-between min-w-0">
              <div>
                <div class="flex items-start justify-between gap-1">
                  <h4 class="text-sm font-bold text-white truncate" :title="bot.name">{{ bot.name }}</h4>
                  <button
                    type="button"
                    @click.stop="emit('delete-character', bot, $event)"
                    class="text-gray-400 hover:text-red-400 p-1.5 rounded-lg hover:bg-red-500/10 transition-all"
                    title="Delete character"
                  >
                    <Trash2 class="w-3.5 h-3.5" />
                  </button>
                </div>
                <p class="text-[11px] text-gray-400 line-clamp-2 mt-1 leading-relaxed">
                  {{ bot.description || bot.first_mes || 'No description provided.' }}
                </p>
                <div v-if="bot.tags && bot.tags.length > 0" class="flex flex-wrap gap-1 mt-2">
                  <span
                    v-for="tag in bot.tags.slice(0, 3)"
                    :key="tag"
                    class="px-1.5 py-0.5 rounded bg-[#202126] text-gray-300 border border-[#2b2d34] text-[10px]"
                  >
                    {{ tag }}
                  </span>
                </div>
              </div>

              <div class="pt-2 flex items-center justify-end gap-2">
                <button
                  type="button"
                  @click.stop="emit('edit-sheet', bot)"
                  class="px-2.5 py-1.5 rounded-lg bg-[#202126] hover:bg-[#282a31] border border-[#2e3038] text-amber-300 text-xs font-semibold flex items-center gap-1"
                >
                  <Sparkles class="w-3 h-3 text-amber-400" />
                  <span>Sheet</span>
                </button>
                <button
                  v-if="activeCharacterId === bot.id || activeCharacterName === bot.name"
                  type="button"
                  disabled
                  class="px-3.5 py-1.5 rounded-lg bg-emerald-950/60 border border-emerald-500/40 text-emerald-300 text-xs font-semibold flex items-center gap-1.5"
                >
                  <Check class="w-3.5 h-3.5" /> Active
                </button>
                <button
                  v-else
                  type="button"
                  @click="emit('select-character', bot)"
                  class="px-4 py-1.5 rounded-lg bg-pink-600 hover:bg-pink-500 text-white text-xs font-semibold flex items-center gap-1.5 shadow-md"
                >
                  <span>Chat Now</span>
                  <ChevronRight class="w-3.5 h-3.5" />
                </button>
              </div>
            </div>
          </div>
        </div>
      </div>

      <div class="flex justify-between items-center pt-3 border-t border-[#26282d] text-xs text-gray-400">
        <span>Tip: Switch characters anytime without losing previous data.</span>
        <button
          type="button"
          @click="emit('close')"
          class="px-4 py-1.5 rounded-xl bg-[#202126] hover:bg-[#27282e] text-white font-medium transition-all"
        >
          Close
        </button>
      </div>
    </div>
  </div>
</template>
