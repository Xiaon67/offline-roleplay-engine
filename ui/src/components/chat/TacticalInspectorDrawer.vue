<script setup lang="ts">
import { ref, computed } from 'vue';
import { Search, X, BookMarked, Sparkles, User, Shield, RefreshCw } from 'lucide-vue-next';
import type {
  ActivatedLore,
  CharacterCard,
  CoreMemory,
  Lorebook,
  ThemeDefinition,
  TokenBudgetUsage,
  UserPersona,
} from '../../types/roleplay';

const props = defineProps<{
  show: boolean;
  currentTheme: ThemeDefinition;
  activeCharacter: CharacterCard;
  activeCharacterAvatar: string;
  activeCharacterTags: string[];
  activePersona: UserPersona | null;
  userName: string;
  coreMemory: CoreMemory;
  trustTierLabel: string;
  messageCount: number;
  attachedLorebooks: Lorebook[];
  activeLoreHits: ActivatedLore[];
  lastTokenUsage: TokenBudgetUsage | null;
  contextLimit: number;
}>();

const emit = defineEmits<{
  (e: 'close'): void;
  (e: 'open-lorebooks'): void;
  (e: 'refresh-lore-hits'): void;
}>();

const inspectorTab = ref<'lorebook' | 'sheet' | 'prompt'>('lorebook');

const totalUsedTokens = computed(() => {
  if (!props.lastTokenUsage) return 0;
  const u = props.lastTokenUsage;
  return (
    u.system_tokens +
    u.persona_tokens +
    u.human_tokens +
    u.archival_tokens +
    u.dialogue_tokens +
    u.generated_tokens
  );
});

const budgetPercent = computed(() =>
  Math.min(100, Math.round((totalUsedTokens.value / Math.max(1, props.contextLimit)) * 100))
);
</script>

<template>
  <aside
    v-if="show"
    class="w-80 flex-shrink-0 border-l flex flex-col justify-between select-none z-20"
    :style="{ backgroundColor: currentTheme.bgSidebar, borderColor: currentTheme.borderColor }"
    aria-label="Tactical Inspector"
  >
    <!-- Header & Tabs -->
    <div class="p-3 border-b border-[#26282d] flex flex-col gap-2.5">
      <div class="flex items-center justify-between">
        <span class="text-xs font-bold text-white flex items-center gap-2">
          <Search class="w-3.5 h-3.5 text-pink-400" />
          <span>Tactical Inspector</span>
        </span>
        <button
          type="button"
          @click="emit('close')"
          aria-label="Close Tactical Inspector"
          class="p-1 rounded-lg text-gray-400 hover:text-white hover:bg-[#25262c] transition-all"
        >
          <X class="w-4 h-4" />
        </button>
      </div>

      <div class="grid grid-cols-3 gap-1 bg-[#121316] p-1 rounded-xl border border-[#25272c] text-[11px] font-semibold">
        <button
          type="button"
          @click="inspectorTab = 'lorebook'"
          class="py-1 rounded-lg transition-all text-center"
          :class="
            inspectorTab === 'lorebook'
              ? 'bg-pink-600/20 text-pink-300 font-bold border border-pink-500/40'
              : 'text-gray-400 hover:text-white'
          "
        >
          Lore ({{ activeLoreHits.length }})
        </button>
        <button
          type="button"
          @click="inspectorTab = 'sheet'"
          class="py-1 rounded-lg transition-all text-center"
          :class="
            inspectorTab === 'sheet'
              ? 'bg-pink-600/20 text-pink-300 font-bold border border-pink-500/40'
              : 'text-gray-400 hover:text-white'
          "
        >
          Bot Sheet
        </button>
        <button
          type="button"
          @click="inspectorTab = 'prompt'"
          class="py-1 rounded-lg transition-all text-center"
          :class="
            inspectorTab === 'prompt'
              ? 'bg-pink-600/20 text-pink-300 font-bold border border-pink-500/40'
              : 'text-gray-400 hover:text-white'
          "
        >
          Prompt
        </button>
      </div>
    </div>

    <!-- Body -->
    <div class="flex-1 overflow-y-auto p-4 space-y-3.5 text-xs custom-scrollbar">
      <!-- TAB 1: LOREBOOK HITS -->
      <div v-if="inspectorTab === 'lorebook'" class="space-y-3">
        <div class="flex items-center justify-between text-gray-400 text-[11px]">
          <span>Attached Lorebooks ({{ attachedLorebooks.length }})</span>
          <div class="flex items-center gap-2">
            <button
              type="button"
              @click="emit('refresh-lore-hits')"
              class="text-gray-400 hover:text-white flex items-center gap-1"
              title="Re-scan recent turns for triggered lore"
            >
              <RefreshCw class="w-3 h-3" />
            </button>
            <button
              type="button"
              @click="emit('open-lorebooks')"
              class="text-pink-400 hover:text-pink-300 flex items-center gap-1 font-semibold"
            >
              <BookMarked class="w-3 h-3" />
              <span>Manage</span>
            </button>
          </div>
        </div>

        <div v-if="attachedLorebooks.length > 0" class="flex flex-wrap gap-1.5">
          <span
            v-for="lb in attachedLorebooks"
            :key="lb.id"
            class="px-2 py-0.5 rounded-lg bg-[#121316] border border-[#26282e] text-[11px] text-gray-200"
          >
            {{ lb.name }} ({{ lb.entry_count }})
          </span>
        </div>
        <div v-else class="p-3 bg-[#121316] rounded-xl border border-[#26282e] text-[11px] text-gray-400">
          No lorebooks attached to {{ activeCharacter.name }}. Attach one in Lorebook Manager or Character Profile.
        </div>

        <!-- Triggered Entries -->
        <div class="p-3 bg-[#121316] rounded-xl border border-pink-500/20 space-y-2">
          <div class="flex items-center justify-between">
            <div class="text-[10px] font-bold text-pink-400 tracking-wider uppercase flex items-center gap-1.5">
              <Sparkles class="w-3 h-3 text-pink-400" />
              <span>Triggered Entries (Recent Turns)</span>
            </div>
            <span class="text-[10px] font-mono text-gray-400">{{ messageCount }} turns</span>
          </div>

          <div v-if="activeLoreHits.length === 0" class="text-[11px] text-gray-500 italic">
            No lore entries currently triggered by recent conversation text.
          </div>

          <div v-else class="space-y-2">
            <div
              v-for="hit in activeLoreHits"
              :key="hit.entry.id"
              class="p-2.5 rounded-lg bg-[#18191d] border border-emerald-500/30 space-y-1"
            >
              <div class="flex items-center justify-between gap-2">
                <span class="font-semibold text-emerald-300 truncate">{{ hit.entry.name }}</span>
                <span class="text-[10px] font-mono text-emerald-400 flex-shrink-0">~{{ hit.token_cost }}t</span>
              </div>
              <p class="text-[11px] text-gray-400 line-clamp-3 leading-relaxed">{{ hit.entry.content }}</p>
              <div class="flex flex-wrap gap-1 pt-0.5">
                <span
                  v-for="k in hit.entry.keys.slice(0, 4)"
                  :key="k"
                  class="text-[9px] px-1.5 py-0.5 rounded bg-black/40 text-gray-400 font-mono"
                >
                  {{ k }}
                </span>
              </div>
            </div>
          </div>
        </div>
      </div>

      <!-- TAB 2: BOT SHEET -->
      <div v-else-if="inspectorTab === 'sheet'" class="space-y-3">
        <div class="flex items-center gap-2.5 pb-2 border-b border-[#26282e]">
          <div class="w-10 h-10 rounded-xl overflow-hidden bg-pink-950/30 border border-pink-500/40 flex-shrink-0 flex items-center justify-center">
            <img v-if="activeCharacterAvatar" :src="activeCharacterAvatar" class="w-full h-full object-cover" />
            <User v-else class="w-4 h-4 text-pink-400" />
          </div>
          <div class="min-w-0">
            <div class="font-bold text-white text-sm truncate">{{ activeCharacter.name }}</div>
            <div class="text-[10px] text-pink-300 font-mono truncate">
              {{ activeCharacterTags.slice(0, 3).join(', ') || 'Roleplay Bot' }}
            </div>
          </div>
        </div>

        <div class="space-y-1">
          <div class="text-[10px] uppercase font-bold text-gray-400">Physical Appearance</div>
          <div class="p-2.5 bg-[#121316] rounded-xl border border-[#26282e] text-gray-200 whitespace-pre-wrap leading-relaxed">
            {{ activeCharacter.appearance || 'Described through narrative prose.' }}
          </div>
        </div>

        <div class="space-y-1">
          <div class="text-[10px] uppercase font-bold text-gray-400">Baseline Attire</div>
          <div class="p-2.5 bg-[#121316] rounded-xl border border-[#26282e] text-gray-200 whitespace-pre-wrap leading-relaxed">
            {{ activeCharacter.clothing || 'Standard clothing.' }}
          </div>
        </div>

        <div class="space-y-1">
          <div class="text-[10px] uppercase font-bold text-gray-400">Personality & Demeanor</div>
          <div class="p-2.5 bg-[#121316] rounded-xl border border-[#26282e] text-gray-200 whitespace-pre-wrap leading-relaxed">
            {{ activeCharacter.personality || 'No personality notes.' }}
          </div>
        </div>

        <div class="space-y-1">
          <div class="text-[10px] uppercase font-bold text-gray-400">Scenario & Setting</div>
          <div class="p-2.5 bg-[#121316] rounded-xl border border-[#26282e] text-gray-200 whitespace-pre-wrap leading-relaxed">
            {{ activeCharacter.scenario || 'Freeform narrative setting.' }}
          </div>
        </div>
      </div>

      <!-- TAB 3: PROMPT & TOKEN BUDGET -->
      <div v-else class="space-y-3">
        <div class="flex items-center justify-between text-[11px] text-gray-400">
          <span class="font-bold text-emerald-400 flex items-center gap-1.5">
            <Shield class="w-3.5 h-3.5 text-emerald-400" />
            <span>KV-Cache Prefix Locked</span>
          </span>
          <span class="text-[10px] px-2 py-0.5 rounded-full bg-emerald-950/40 text-emerald-300 border border-emerald-500/30 font-mono">
            100% Cache Match
          </span>
        </div>

        <!-- Token Budget Breakdown (if available from last turn) -->
        <div v-if="lastTokenUsage" class="p-3 bg-[#121316] rounded-xl border border-[#26282e] space-y-2">
          <div class="flex items-center justify-between text-[11px]">
            <span class="font-bold text-gray-300">Last Turn Token Budget</span>
            <span class="font-mono text-pink-300">{{ totalUsedTokens }} / {{ contextLimit }} ({{ budgetPercent }}%)</span>
          </div>
          <div class="w-full h-1.5 bg-[#1e2026] rounded-full overflow-hidden">
            <div
              class="h-full bg-gradient-to-r from-emerald-500 via-pink-500 to-rose-500 transition-all"
              :style="{ width: `${budgetPercent}%` }"
            ></div>
          </div>
          <div class="grid grid-cols-2 gap-1.5 text-[10px] font-mono text-gray-400 pt-1">
            <span>System: {{ lastTokenUsage.system_tokens }}t</span>
            <span>Persona: {{ lastTokenUsage.persona_tokens }}t</span>
            <span>Dialogue: {{ lastTokenUsage.dialogue_tokens }}t</span>
            <span>Generated: {{ lastTokenUsage.generated_tokens }}t</span>
          </div>
        </div>

        <div class="p-3 bg-[#121316] rounded-xl border border-emerald-500/30 space-y-2">
          <div class="text-[10px] uppercase font-bold text-emerald-400 tracking-wider">
            Immutable Prefix Dossier (messages[0])
          </div>
          <div class="text-[11px] text-gray-300 leading-relaxed font-mono whitespace-pre-wrap max-h-48 overflow-y-auto custom-scrollbar p-2 bg-black/40 rounded-lg">
You are an uncensored roleplay companion embodying {{ activeCharacter.name }}.
### CHARACTER PROFILE & IMMUTABLE ANATOMY
- Name: {{ activeCharacter.name }}
- Appearance: {{ activeCharacter.appearance || 'Described in prompt' }}
- Baseline Clothing: {{ activeCharacter.clothing || 'Standard clothing' }}
### USER PERSONA DOSSIER
- Name: {{ activePersona ? activePersona.name : userName }}
- Gender/Pronouns: {{ activePersona?.gender_identity || 'Not set' }} ({{ activePersona?.pronouns || 'they/them' }})
- Anatomy: {{ activePersona?.physical_appearance || 'Not set' }}
          </div>
        </div>

        <div class="p-3 bg-[#121316] rounded-xl border border-pink-500/30 space-y-2">
          <div class="text-[10px] uppercase font-bold text-pink-400 tracking-wider">
            Depth-1 Pre-Turn Dynamic Block
          </div>
          <div class="text-[11px] text-gray-300 leading-relaxed font-mono whitespace-pre-wrap max-h-48 overflow-y-auto custom-scrollbar p-2 bg-black/40 rounded-lg">
[CURRENT CONTEXT & ACTIVE STATE — Turn #{{ messageCount }}]
- Location: {{ coreMemory.current_scene_location }}
- {{ activeCharacter.name }} Mood: {{ coreMemory.current_mood }}
- Dynamic Attire:
  * {{ activeCharacter.name }}: {{ coreMemory.character_attire || activeCharacter.clothing || 'Baseline' }}
  * {{ activePersona ? activePersona.name : 'You' }}: {{ coreMemory.user_attire || (activePersona ? activePersona.default_clothing.join(', ') : 'Casual') }}
- Trust Score: {{ coreMemory.trust_score.toFixed(1) }}/100 ({{ coreMemory.intimacy_stage }})
- Directive: {{ trustTierLabel }} emotional boundary enforcement.
          </div>
        </div>
      </div>
    </div>
  </aside>
</template>
