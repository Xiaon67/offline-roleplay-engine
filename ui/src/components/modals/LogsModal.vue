<script setup lang="ts">
import { ref } from 'vue';
import { Terminal, Check, Copy, X } from 'lucide-vue-next';
import type { SystemLog } from '../../types/roleplay';

const props = defineProps<{
  show: boolean;
  logs: SystemLog[];
}>();

const emit = defineEmits<{
  (e: 'close'): void;
  (e: 'clear'): void;
}>();

const logsCopied = ref(false);
const levelFilter = ref<'all' | 'info' | 'warn' | 'error'>('all');

async function copyAll() {
  const fullLog = props.logs
    .map(
      (l) =>
        `[${l.time}] [${l.level.toUpperCase()}] [${l.category}]: ${l.message}${
          l.rawDetails ? `\nDetails: ${l.rawDetails}` : ''
        }`
    )
    .join('\n');

  try {
    await navigator.clipboard.writeText(fullLog);
    logsCopied.value = true;
    setTimeout(() => {
      logsCopied.value = false;
    }, 2500);
  } catch (e) {
    console.error('Logs copy failed:', e);
  }
}
</script>

<template>
  <div
    v-if="show"
    @click.self="emit('close')"
    @keydown.esc="emit('close')"
    role="dialog"
    aria-modal="true"
    aria-label="System Diagnostics & Logs"
    class="fixed inset-0 bg-black/65 backdrop-blur-sm flex items-center justify-center z-50 p-4"
  >
    <div
      class="bg-[#18191d] border border-[#2c2e33] rounded-2xl w-full max-w-3xl p-6 shadow-2xl space-y-4 ui-fade-in flex flex-col max-h-[85vh]"
    >
      <div class="flex justify-between items-center pb-3 border-b border-[#26282d] gap-3">
        <div class="flex items-center gap-2">
          <Terminal class="w-5 h-5 text-emerald-400" />
          <h3 class="text-base font-bold text-white">System Diagnostics & Logs</h3>
          <span class="text-[11px] font-mono text-gray-400">({{ logs.length }})</span>
        </div>

        <div class="flex items-center gap-2">
          <div class="flex items-center bg-[#121316] border border-[#282a30] rounded-lg p-0.5 text-[11px]">
            <button
              v-for="lvl in (['all', 'info', 'warn', 'error'] as const)"
              :key="lvl"
              type="button"
              @click="levelFilter = lvl"
              class="px-2 py-0.5 rounded capitalize transition-colors"
              :class="levelFilter === lvl ? 'bg-[#25272e] text-white font-semibold' : 'text-gray-400 hover:text-white'"
            >
              {{ lvl }}
            </button>
          </div>

          <button
            type="button"
            @click="copyAll"
            class="px-3 py-1.5 bg-emerald-600/20 hover:bg-emerald-600/30 text-emerald-300 border border-emerald-500/40 rounded-lg text-xs font-medium flex items-center gap-1.5 transition-all shadow-sm"
          >
            <Check v-if="logsCopied" class="w-3.5 h-3.5 text-emerald-400" />
            <Copy v-else class="w-3.5 h-3.5" />
            <span>{{ logsCopied ? 'Copied Full Logs!' : 'Copy All Logs' }}</span>
          </button>

          <button
            type="button"
            @click="emit('close')"
            aria-label="Close Logs"
            class="text-gray-400 hover:text-white p-1"
          >
            <X class="w-4 h-4" />
          </button>
        </div>
      </div>

      <div class="flex-1 overflow-y-auto space-y-2 pr-1 font-mono text-xs custom-scrollbar">
        <div
          v-for="l in logs.filter((item) => levelFilter === 'all' || item.level === levelFilter)"
          :key="l.id"
          class="p-2.5 rounded-lg border bg-[#141517] space-y-1 select-text"
          :class="
            l.level === 'error'
              ? 'border-red-900/60 text-red-300'
              : l.level === 'warn'
                ? 'border-amber-900/60 text-amber-300'
                : 'border-[#232428] text-gray-300'
          "
        >
          <div class="flex items-center justify-between text-[11px] text-gray-500">
            <span class="font-bold text-gray-400">[{{ l.category }}]</span>
            <span>{{ l.time }}</span>
          </div>
          <div class="text-xs leading-relaxed">{{ l.message }}</div>
          <div
            v-if="l.rawDetails"
            class="text-[10px] text-gray-400 bg-black/30 p-2 rounded border border-white/5 whitespace-pre-wrap"
          >
            {{ l.rawDetails }}
          </div>
        </div>
        <div
          v-if="logs.filter((item) => levelFilter === 'all' || item.level === levelFilter).length === 0"
          class="py-10 text-center text-gray-500"
        >
          No logs matching "{{ levelFilter }}".
        </div>
      </div>

      <div class="flex justify-between items-center pt-2 border-t border-[#26282d]">
        <button
          type="button"
          @click="emit('clear')"
          class="px-3 py-1.5 rounded-lg bg-[#202126] hover:bg-[#282a30] text-xs text-gray-400 hover:text-white transition-all"
        >
          Clear History
        </button>
        <button
          type="button"
          @click="emit('close')"
          class="px-4 py-1.5 rounded-xl bg-pink-600 hover:bg-pink-500 text-xs text-white font-semibold"
        >
          Close
        </button>
      </div>
    </div>
  </div>
</template>
