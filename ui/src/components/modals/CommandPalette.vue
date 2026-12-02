<script setup lang="ts">
import { ref, watch, nextTick } from 'vue';
import { Search, X } from 'lucide-vue-next';
import type { CommandAction } from '../../types/roleplay';

const props = defineProps<{
  show: boolean;
  items: CommandAction[];
  query: string;
}>();

const emit = defineEmits<{
  (e: 'close'): void;
  (e: 'update:query', val: string): void;
  (e: 'execute', item: CommandAction): void;
}>();

const selectedIndex = ref(0);
const searchInputRef = ref<HTMLInputElement | null>(null);

watch(
  () => props.show,
  (visible) => {
    if (visible) {
      selectedIndex.value = 0;
      nextTick(() => searchInputRef.value?.focus());
    }
  }
);

watch(
  () => props.items.length,
  (len) => {
    if (selectedIndex.value >= len) {
      selectedIndex.value = Math.max(0, len - 1);
    }
  }
);

function moveSelection(delta: number) {
  if (props.items.length === 0) return;
  selectedIndex.value = (selectedIndex.value + delta + props.items.length) % props.items.length;
}

function triggerSelected() {
  const item = props.items[selectedIndex.value];
  if (item) emit('execute', item);
}
</script>

<template>
  <div
    v-if="show"
    @click.self="emit('close')"
    role="dialog"
    aria-modal="true"
    aria-label="Global Command Palette"
    class="fixed inset-0 bg-black/75 backdrop-blur-sm flex items-start justify-center z-[90] pt-24 p-4 ui-fade-in"
  >
    <div
      class="w-full max-w-xl rounded-2xl bg-[#141518] border border-pink-500/40 shadow-2xl overflow-hidden flex flex-col max-h-[70vh]"
      @click.stop
    >
      <div class="p-3.5 border-b border-[#252830] flex items-center gap-3 bg-[#181a1f]">
        <Search class="w-4 h-4 text-pink-400 flex-shrink-0" />
        <input
          ref="searchInputRef"
          :value="query"
          @input="emit('update:query', ($event.target as HTMLInputElement).value)"
          type="text"
          placeholder="Search bots, jump to views, switch layout, or trigger commands..."
          class="flex-1 bg-transparent text-sm text-white placeholder-gray-500 outline-none select-text"
          @keydown.down.prevent="moveSelection(1)"
          @keydown.up.prevent="moveSelection(-1)"
          @keydown.enter.prevent="triggerSelected"
          @keydown.esc="emit('close')"
        />
        <button
          type="button"
          @click="emit('close')"
          aria-label="Close Command Palette"
          class="p-1 rounded-lg text-gray-400 hover:text-white hover:bg-[#202228]"
        >
          <X class="w-4 h-4" />
        </button>
      </div>

      <div class="overflow-y-auto p-2 space-y-1 custom-scrollbar max-h-96">
        <div v-if="items.length === 0" class="py-8 text-center text-xs text-gray-500">
          No matching commands or characters found
        </div>
        <button
          v-for="(item, idx) in items"
          :key="item.id"
          type="button"
          @click="emit('execute', item)"
          @mouseenter="selectedIndex = idx"
          class="w-full p-2.5 rounded-xl text-left flex items-center justify-between gap-3 transition-colors"
          :class="
            idx === selectedIndex
              ? 'bg-pink-600/20 text-white border border-pink-500/40'
              : 'hover:bg-[#1a1c22] text-gray-300 border border-transparent'
          "
        >
          <div class="min-w-0 flex-1">
            <div class="text-xs font-semibold text-white flex items-center gap-2">
              <span>{{ item.title }}</span>
              <span class="text-[9px] px-1.5 py-0.5 rounded bg-[#202228] text-gray-400 uppercase font-mono">
                {{ item.category }}
              </span>
            </div>
            <div v-if="item.subtitle" class="text-[11px] text-gray-400 truncate mt-0.5">{{ item.subtitle }}</div>
          </div>
          <span
            v-if="item.badge"
            class="px-2 py-0.5 rounded-md bg-pink-500/20 text-pink-300 text-[10px] font-mono font-medium flex-shrink-0"
          >
            {{ item.badge }}
          </span>
        </button>
      </div>

      <div class="p-2.5 px-4 bg-[#101114] border-t border-[#202228] flex items-center justify-between text-[10px] text-gray-500 font-mono">
        <div class="flex items-center gap-3">
          <span>&uarr;&darr; Navigate</span>
          <span>&crarr; Select</span>
          <span>Esc Close</span>
        </div>
        <span>Offline Neural Engine</span>
      </div>
    </div>
  </div>
</template>
