<script setup lang="ts">
import { ref, watch } from 'vue';
import { Brain, X } from 'lucide-vue-next';

const props = defineProps<{
  show: boolean;
  characterName: string;
  personaName: string;
  initialMood: string;
  initialLocation: string;
  initialCharAttire: string;
  initialUserAttire: string;
}>();

const emit = defineEmits<{
  (e: 'close'): void;
  (
    e: 'apply',
    payload: { mood: string; location: string; charAttire: string; userAttire: string }
  ): void;
}>();

const mood = ref('');
const location = ref('');
const charAttire = ref('');
const userAttire = ref('');

watch(
  () => props.show,
  (visible) => {
    if (visible) {
      mood.value = props.initialMood;
      location.value = props.initialLocation;
      charAttire.value = props.initialCharAttire;
      userAttire.value = props.initialUserAttire;
    }
  }
);

function submit() {
  emit('apply', {
    mood: mood.value.trim() || 'Neutral',
    location: location.value.trim() || 'Unknown',
    charAttire: charAttire.value.trim(),
    userAttire: userAttire.value.trim(),
  });
}
</script>

<template>
  <div
    v-if="show"
    @click.self="emit('close')"
    @keydown.esc="emit('close')"
    role="dialog"
    aria-modal="true"
    aria-label="Live Letta State Adjustment"
    class="fixed inset-0 bg-black/80 backdrop-blur-sm flex items-center justify-center z-50 p-4"
  >
    <div
      class="bg-[#18191d] border border-pink-500/40 rounded-2xl w-full max-w-lg p-5 shadow-2xl space-y-4 ui-fade-in"
    >
      <div class="flex justify-between items-center pb-2 border-b border-[#26282d]">
        <div class="flex items-center gap-2 text-pink-400 font-bold text-sm">
          <Brain class="w-4 h-4 text-pink-400" />
          <span>Live Letta State Adjustment</span>
        </div>
        <button
          type="button"
          @click="emit('close')"
          aria-label="Close"
          class="text-gray-400 hover:text-white"
        >
          <X class="w-4 h-4" />
        </button>
      </div>

      <div class="space-y-3 text-xs">
        <div>
          <label class="block text-gray-400 text-[10px] uppercase font-semibold mb-1">
            Current Scene Location
          </label>
          <input
            v-model="location"
            type="text"
            class="w-full bg-[#121316] border border-[#2c2e33] rounded-xl px-3 py-2 text-white outline-none focus:border-pink-500/50 select-text"
          />
        </div>

        <div>
          <label class="block text-gray-400 text-[10px] uppercase font-semibold mb-1">
            {{ characterName }} Emotional Mood
          </label>
          <input
            v-model="mood"
            type="text"
            class="w-full bg-[#121316] border border-[#2c2e33] rounded-xl px-3 py-2 text-white outline-none focus:border-pink-500/50 select-text"
          />
        </div>

        <div>
          <label class="block text-gray-400 text-[10px] uppercase font-semibold mb-1">
            {{ characterName }} Active Dynamic Attire
          </label>
          <input
            v-model="charAttire"
            type="text"
            class="w-full bg-[#121316] border border-[#2c2e33] rounded-xl px-3 py-2 text-white outline-none focus:border-pink-500/50 select-text"
          />
        </div>

        <div>
          <label class="block text-gray-400 text-[10px] uppercase font-semibold mb-1">
            {{ personaName }} Active Attire
          </label>
          <input
            v-model="userAttire"
            type="text"
            class="w-full bg-[#121316] border border-[#2c2e33] rounded-xl px-3 py-2 text-white outline-none focus:border-pink-500/50 select-text"
          />
        </div>
      </div>

      <div class="flex justify-end gap-2 pt-2 border-t border-[#26282d]">
        <button
          type="button"
          @click="emit('close')"
          class="px-3.5 py-1.5 rounded-xl bg-[#202126] hover:bg-[#282930] text-gray-300 text-xs"
        >
          Cancel
        </button>
        <button
          type="button"
          @click="submit"
          class="px-4 py-1.5 rounded-xl bg-pink-600 hover:bg-pink-500 text-white font-bold text-xs"
        >
          Apply Changes
        </button>
      </div>
    </div>
  </div>
</template>
