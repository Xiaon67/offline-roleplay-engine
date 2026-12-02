<script setup lang="ts">
import { ref, watch, nextTick } from 'vue';
import { Trash2, Pencil, AlertTriangle } from 'lucide-vue-next';

const props = withDefaults(
  defineProps<{
    show: boolean;
    title: string;
    message: string;
    confirmText?: string;
    confirmClass?: string;
    mode?: 'confirm' | 'prompt';
    initialValue?: string;
    placeholder?: string;
  }>(),
  {
    confirmText: 'Confirm',
    confirmClass: 'bg-red-600 hover:bg-red-700',
    mode: 'confirm',
    initialValue: '',
    placeholder: '',
  }
);

const emit = defineEmits<{
  (e: 'cancel'): void;
  (e: 'confirm', value?: string): void;
}>();

const inputVal = ref('');
const inputRef = ref<HTMLInputElement | null>(null);

watch(
  () => props.show,
  (visible) => {
    if (visible) {
      inputVal.value = props.initialValue || '';
      if (props.mode === 'prompt') {
        nextTick(() => {
          inputRef.value?.focus();
          inputRef.value?.select();
        });
      }
    }
  }
);

function submit() {
  if (props.mode === 'prompt') {
    const trimmed = inputVal.value.trim();
    if (!trimmed) return;
    emit('confirm', trimmed);
  } else {
    emit('confirm');
  }
}
</script>

<template>
  <div
    v-if="show"
    @click.self="emit('cancel')"
    @keydown.esc="emit('cancel')"
    role="dialog"
    aria-modal="true"
    :aria-label="title"
    class="fixed inset-0 bg-black/80 backdrop-blur-sm flex items-center justify-center z-[100] p-4"
  >
    <div
      class="bg-[#18191d] rounded-2xl w-full max-w-md p-6 shadow-2xl space-y-4 ui-fade-in flex flex-col border"
      :class="mode === 'prompt' ? 'border-pink-500/40' : 'border-red-500/40'"
    >
      <div class="flex items-center gap-3">
        <div
          class="w-10 h-10 rounded-xl flex items-center justify-center flex-shrink-0 border"
          :class="
            mode === 'prompt'
              ? 'bg-pink-500/10 border-pink-500/30 text-pink-400'
              : 'bg-red-500/10 border-red-500/30 text-red-400'
          "
        >
          <Pencil v-if="mode === 'prompt'" class="w-5 h-5" />
          <Trash2 v-else-if="confirmText.toLowerCase().includes('delete')" class="w-5 h-5" />
          <AlertTriangle v-else class="w-5 h-5" />
        </div>
        <div>
          <h3 class="text-base font-bold text-white">{{ title }}</h3>
          <p class="text-xs text-gray-400 mt-0.5">
            {{ mode === 'prompt' ? 'Enter a value and press Save' : 'Please confirm your action' }}
          </p>
        </div>
      </div>

      <p
        v-if="message"
        class="text-xs text-gray-300 leading-relaxed bg-[#121316] p-3 rounded-xl border border-[#26282d]"
      >
        {{ message }}
      </p>

      <input
        v-if="mode === 'prompt'"
        ref="inputRef"
        v-model="inputVal"
        @keydown.enter.prevent="submit"
        :placeholder="placeholder"
        class="w-full bg-[#121316] border border-[#2c2e33] focus:border-pink-500/60 rounded-xl px-3.5 py-2.5 text-xs text-white outline-none select-text"
      />

      <div class="flex justify-end gap-2.5 pt-2">
        <button
          type="button"
          @click="emit('cancel')"
          class="px-4 py-2 rounded-xl bg-[#202126] hover:bg-[#282a31] text-xs text-gray-300 font-medium transition-all"
        >
          Cancel
        </button>
        <button
          type="button"
          @click="submit"
          class="px-5 py-2 rounded-xl text-xs text-white font-bold shadow-md transition-all"
          :class="confirmClass"
        >
          {{ confirmText }}
        </button>
      </div>
    </div>
  </div>
</template>
