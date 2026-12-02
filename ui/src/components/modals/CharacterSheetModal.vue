<script setup lang="ts">
import { ref } from 'vue';
import { User, X, FileText, Sparkles, Trash2, Check } from 'lucide-vue-next';
import VisualScannerPanel, { type CharacterVisualModel } from '../character/VisualScannerPanel.vue';

const props = defineProps<{
  show: boolean;
  sheet: {
    id: string;
    name: string;
    avatar: string;
    appearance: string;
    clothing: string;
    personality: string;
    scenario: string;
    description: string;
    first_mes: string;
  };
  avatarUrl: string;
  activeCharacterId: string;
  activeCoreAttire?: string;
  isSaving: boolean;
  visualModel: CharacterVisualModel;
  activeModelId: string;
  availableModels: string[];
}>();

const emit = defineEmits<{
  (e: 'close'): void;
  (e: 'save'): void;
  (e: 'delete'): void;
  (e: 'update:visualModel', val: CharacterVisualModel): void;
  (e: 'visual-saved', val: CharacterVisualModel): void;
}>();

const modalSheetTab = ref<'manual' | 'scanner'>('manual');
</script>

<template>
  <div
    v-if="show"
    @click.self="emit('close')"
    @keydown.esc="emit('close')"
    role="dialog"
    aria-modal="true"
    aria-label="Character Identity & Attire"
    class="fixed inset-0 bg-black/80 backdrop-blur-sm flex items-center justify-center z-50 p-4"
  >
    <div
      class="bg-[#18191d] border border-[#2c2e33] rounded-2xl w-full max-w-4xl p-6 shadow-2xl space-y-4 ui-fade-in flex flex-col max-h-[90vh]"
    >
      <!-- Header -->
      <div class="flex justify-between items-center pb-3 border-b border-[#26282d]">
        <div class="flex items-center gap-3">
          <div class="w-11 h-11 rounded-xl overflow-hidden border border-pink-500/40 bg-pink-950/20 flex items-center justify-center flex-shrink-0 shadow-md">
            <img v-if="avatarUrl" :src="avatarUrl" :alt="sheet.name" class="w-full h-full object-cover" />
            <User v-else class="w-5 h-5 text-pink-400" />
          </div>
          <div>
            <h3 class="text-base font-bold text-white flex items-center gap-2">
              <span>{{ sheet.name }}</span>
              <span class="text-[10px] px-2 py-0.5 rounded-full bg-pink-500/20 text-pink-300 border border-pink-500/30 font-medium">
                Character Identity & Attire
              </span>
            </h3>
            <p class="text-[11px] text-gray-400 mt-0.5">
              Physical appearance and current clothing are permanently injected into the AI's prompt context.
            </p>
          </div>
        </div>
        <button
          type="button"
          @click="emit('close')"
          aria-label="Close Character Sheet"
          class="p-1.5 rounded-lg text-gray-400 hover:text-white hover:bg-[#25262c] transition-all cursor-pointer"
        >
          <X class="w-4 h-4" />
        </button>
      </div>

      <!-- Mode Tabs -->
      <div class="flex items-center gap-2 border-b border-[#26282d] pb-2 text-xs">
        <button
          type="button"
          @click="modalSheetTab = 'manual'"
          class="px-3.5 py-1.5 rounded-xl font-semibold flex items-center gap-1.5 transition-all cursor-pointer"
          :class="
            modalSheetTab === 'manual'
              ? 'bg-pink-600/20 text-pink-300 border border-pink-500/50 shadow-sm'
              : 'text-gray-400 hover:text-white hover:bg-[#1a1b1e] border border-transparent'
          "
        >
          <FileText class="w-3.5 h-3.5 text-pink-400" />
          <span>Roleplay Character Sheet</span>
        </button>
        <button
          type="button"
          @click="modalSheetTab = 'scanner'"
          class="px-3.5 py-1.5 rounded-xl font-semibold flex items-center gap-1.5 transition-all cursor-pointer"
          :class="
            modalSheetTab === 'scanner'
              ? 'bg-gradient-to-r from-violet-600/30 to-fuchsia-600/30 text-violet-200 border border-violet-500/50 shadow-sm'
              : 'text-gray-400 hover:text-white hover:bg-[#1a1b1e] border border-transparent'
          "
        >
          <Sparkles class="w-3.5 h-3.5 text-violet-400" />
          <span>AI Visual Scanner & Wardrobe Fidelity</span>
        </button>
      </div>

      <!-- Tab 1: Manual Sheet -->
      <div v-if="modalSheetTab === 'manual'" class="flex-1 overflow-y-auto space-y-4 pr-1 text-xs custom-scrollbar">
        <div>
          <label class="text-gray-200 font-semibold flex items-center justify-between mb-1">
            <span class="flex items-center gap-1.5">
              <Sparkles class="w-3.5 h-3.5 text-amber-400" />
              <span>Physical Appearance & Biological Features</span>
            </span>
            <span class="text-[10px] text-gray-500 font-normal">Hair, eyes, body type, distinguishing traits</span>
          </label>
          <textarea
            v-model="sheet.appearance"
            rows="3"
            class="w-full bg-[#121316] border border-[#2c2e33] focus:border-pink-500/60 rounded-xl p-3 text-white text-xs outline-none select-text"
          ></textarea>
        </div>

        <div>
          <label class="text-gray-200 font-semibold flex items-center justify-between mb-1">
            <span>Current Clothing & Attire (What {{ sheet.name }} is wearing)</span>
            <span class="text-[10px] text-pink-400 font-medium">Injected in System Prompt</span>
          </label>
          <div
            v-if="sheet.id === activeCharacterId && activeCoreAttire && activeCoreAttire !== sheet.clothing"
            class="mb-2 p-2.5 rounded-lg bg-pink-500/10 border border-pink-500/30"
          >
            <div class="flex items-center justify-between text-[11px]">
              <span class="text-pink-300 font-semibold">Active Story Wardrobe (Changed during chat):</span>
              <button
                type="button"
                @click="sheet.clothing = activeCoreAttire"
                class="text-[10px] text-pink-400 hover:text-pink-300 underline font-medium"
              >
                Copy to Base Outfit
              </button>
            </div>
            <div class="text-xs text-white font-medium mt-1">{{ activeCoreAttire }}</div>
          </div>
          <textarea
            v-model="sheet.clothing"
            rows="3"
            class="w-full bg-[#121316] border border-[#2c2e33] focus:border-pink-500/60 rounded-xl p-3 text-white text-xs outline-none select-text"
          ></textarea>
        </div>

        <div>
          <label class="text-gray-200 font-semibold block mb-1">Personality & Tone</label>
          <textarea
            v-model="sheet.personality"
            rows="2"
            class="w-full bg-[#121316] border border-[#2c2e33] focus:border-pink-500/60 rounded-xl p-3 text-white text-xs outline-none select-text"
          ></textarea>
        </div>

        <div>
          <label class="text-gray-200 font-semibold block mb-1">Scenario & Setting</label>
          <textarea
            v-model="sheet.scenario"
            rows="2"
            class="w-full bg-[#121316] border border-[#2c2e33] focus:border-pink-500/60 rounded-xl p-3 text-white text-xs outline-none select-text"
          ></textarea>
        </div>

        <div>
          <label class="text-gray-200 font-semibold block mb-1">Backstory & Lore</label>
          <textarea
            v-model="sheet.description"
            rows="2"
            class="w-full bg-[#121316] border border-[#2c2e33] focus:border-pink-500/60 rounded-xl p-3 text-white text-xs outline-none select-text"
          ></textarea>
        </div>
      </div>

      <!-- Tab 2: AI Visual Scanner -->
      <div v-if="modalSheetTab === 'scanner'" class="flex-1 overflow-y-auto pr-1 custom-scrollbar">
        <VisualScannerPanel
          :modelValue="visualModel"
          :activeModelId="activeModelId"
          :availableModels="availableModels"
          @update:modelValue="emit('update:visualModel', $event)"
          @saved="emit('visual-saved', $event)"
        />
      </div>

      <!-- Footer -->
      <div class="flex justify-between items-center pt-3 border-t border-[#26282d]">
        <button
          v-if="sheet.id"
          type="button"
          @click="emit('delete')"
          class="px-3.5 py-2 rounded-xl bg-red-950/40 hover:bg-red-900/60 border border-red-500/30 text-xs text-red-300 hover:text-white transition-all flex items-center gap-1.5"
        >
          <Trash2 class="w-3.5 h-3.5 text-red-400" />
          <span>Delete Character</span>
        </button>
        <div v-else class="text-[11px] text-gray-400">Updates take effect immediately on your next message.</div>

        <div class="flex items-center gap-2">
          <button
            type="button"
            @click="emit('close')"
            class="px-4 py-2 rounded-xl bg-[#202126] hover:bg-[#27282e] text-xs text-gray-300 hover:text-white transition-all border border-[#2c2e33]"
          >
            Cancel
          </button>
          <button
            type="button"
            @click="emit('save')"
            :disabled="isSaving"
            class="px-5 py-2 rounded-xl bg-pink-600 hover:bg-pink-500 text-xs text-white font-semibold transition-all shadow-md flex items-center gap-1.5"
          >
            <Check class="w-4 h-4" />
            <span>{{ isSaving ? 'Saving...' : 'Save Character Sheet' }}</span>
          </button>
        </div>
      </div>
    </div>
  </div>
</template>
