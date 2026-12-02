<script setup lang="ts">
import { ref } from 'vue';
import { Upload, X, Sparkles, Copy, Globe, Loader2, AlertCircle, Check } from 'lucide-vue-next';

defineProps<{
  show: boolean;
  isImporting: boolean;
  clipboardAutoImporting: boolean;
  importError: string;
  cardUrlInput: string;
  jsonInputText: string;
}>();

const emit = defineEmits<{
  (e: 'close'): void;
  (e: 'update:cardUrlInput', val: string): void;
  (e: 'update:jsonInputText', val: string): void;
  (e: 'clear-error'): void;
  (e: 'import-url'): void;
  (e: 'import-json'): void;
  (e: 'auto-import-clipboard'): void;
  (e: 'file-upload', ev: Event): void;
  (e: 'drop-file', ev: DragEvent): void;
  (e: 'copy-error'): void;
}>();

const importTab = ref<'file' | 'url' | 'json'>('file');
const isCardDragOver = ref(false);
const importErrorCopied = ref(false);

function handleCopyError() {
  emit('copy-error');
  importErrorCopied.value = true;
  setTimeout(() => {
    importErrorCopied.value = false;
  }, 2500);
}
</script>

<template>
  <div
    v-if="show"
    @click.self="emit('close')"
    @keydown.esc="emit('close')"
    role="dialog"
    aria-modal="true"
    aria-label="Import Character Card"
    class="fixed inset-0 bg-black/75 backdrop-blur-sm flex items-center justify-center z-50 p-4"
  >
    <div
      class="bg-[#18191d] border border-[#2c2e33] rounded-2xl w-full max-w-xl p-6 shadow-2xl space-y-4 ui-fade-in flex flex-col max-h-[90vh]"
    >
      <!-- Header -->
      <div class="flex justify-between items-center pb-3 border-b border-[#26282d]">
        <div class="flex items-center gap-2.5">
          <div class="p-2 rounded-xl bg-pink-500/10 border border-pink-500/30 text-pink-400">
            <Upload class="w-5 h-5" />
          </div>
          <div>
            <h3 class="text-base font-bold text-white">Import Character Card</h3>
            <p class="text-[11px] text-gray-400">Upload TavernCard V2 PNG/JSON, fetch a direct card file URL, or paste JSON</p>
          </div>
        </div>
        <button
          type="button"
          @click="emit('close')"
          aria-label="Close Import Modal"
          class="text-gray-400 hover:text-white p-1 rounded-lg hover:bg-[#25282f] transition-all"
        >
          <X class="w-4 h-4" />
        </button>
      </div>

      <!-- Tabs -->
      <div class="grid grid-cols-3 gap-1 bg-[#121316] p-1 rounded-xl border border-[#26282d] text-xs font-semibold select-none">
        <button
          type="button"
          @click="importTab = 'file'; emit('clear-error')"
          class="py-2 px-2 rounded-lg transition-all flex items-center justify-center gap-1.5"
          :class="importTab === 'file' ? 'bg-pink-600 text-white shadow-md' : 'text-gray-400 hover:text-white'"
        >
          <Upload class="w-3.5 h-3.5" />
          <span>File Upload</span>
        </button>
        <button
          type="button"
          @click="importTab = 'url'; emit('clear-error')"
          class="py-2 px-2 rounded-lg transition-all flex items-center justify-center gap-1.5"
          :class="importTab === 'url' ? 'bg-pink-600 text-white shadow-md' : 'text-gray-400 hover:text-white'"
        >
          <Globe class="w-3.5 h-3.5" />
          <span>Direct Card URL</span>
        </button>
        <button
          type="button"
          @click="importTab = 'json'; emit('clear-error')"
          class="py-2 px-2 rounded-lg transition-all flex items-center justify-center gap-1.5"
          :class="importTab === 'json' ? 'bg-pink-600 text-white shadow-md' : 'text-gray-400 hover:text-white'"
        >
          <Copy class="w-3.5 h-3.5" />
          <span>Paste JSON</span>
        </button>
      </div>

      <!-- TAB 1: File Upload -->
      <div v-if="importTab === 'file'" class="space-y-3 text-xs">
        <div
          class="border-2 border-dashed rounded-2xl p-8 text-center transition-all cursor-pointer flex flex-col items-center justify-center space-y-3"
          :class="isCardDragOver ? 'border-pink-500 bg-pink-500/10' : 'border-[#2c2e33] hover:border-pink-500/50 bg-[#121316]'"
          @dragover.prevent="isCardDragOver = true"
          @dragleave.prevent="isCardDragOver = false"
          @drop.prevent="isCardDragOver = false; emit('drop-file', $event)"
        >
          <div class="w-12 h-12 rounded-2xl bg-pink-500/10 border border-pink-500/30 flex items-center justify-center text-pink-400">
            <Upload class="w-6 h-6" />
          </div>
          <div>
            <p class="text-sm font-bold text-white">Click or drag character card file here</p>
            <p class="text-[11px] text-gray-500 mt-0.5">
              Supports TavernCard V2 (.png with embedded metadata), .card.json, and .json files
            </p>
          </div>
          <input
            type="file"
            accept=".png,.json,.card.json"
            @change="emit('file-upload', $event)"
            class="hidden"
            id="card-file-input"
          />
          <label
            for="card-file-input"
            class="px-5 py-2 bg-[#202126] hover:bg-[#282a31] text-white rounded-xl text-xs font-semibold cursor-pointer border border-[#2e3037] inline-block transition-all shadow-sm"
          >
            Browse Files
          </label>
        </div>
      </div>

      <!-- TAB 2: Direct Card File URL (.png / .json) -->
      <div v-if="importTab === 'url'" class="space-y-3.5 text-xs">
        <div>
          <label class="text-gray-200 block mb-1 font-semibold">Direct Character Card File URL (.png or .json)</label>
          <div class="relative">
            <input
              :value="cardUrlInput"
              @input="emit('update:cardUrlInput', ($event.target as HTMLInputElement).value)"
              placeholder="https://example.com/cards/character.png or .../card.json"
              class="w-full bg-[#121316] border border-[#2c2e33] focus:border-pink-500/60 rounded-xl px-4 py-3 text-white placeholder-gray-500 outline-none select-text transition-all font-mono text-xs shadow-inner"
              @keydown.enter="emit('import-url')"
            />
            <button
              v-if="cardUrlInput"
              type="button"
              @click="emit('update:cardUrlInput', '')"
              class="absolute right-3 top-1/2 -translate-y-1/2 text-gray-500 hover:text-white"
            >
              <X class="w-4 h-4" />
            </button>
          </div>
        </div>

        <div class="bg-[#141517] border border-pink-500/30 p-3.5 rounded-xl space-y-1.5">
          <div class="font-bold text-pink-300 flex items-center gap-1.5 text-xs">
            <Globe class="w-3.5 h-3.5 text-pink-400" />
            <span>Direct TavernCard V2 File Fetch</span>
          </div>
          <p class="text-[11px] text-gray-400 leading-relaxed">
            Downloads a user-supplied <code class="text-pink-300">.png</code> (TavernCard V2 metadata) or <code class="text-pink-300">.json</code> card file directly over HTTP/HTTPS.
          </p>
        </div>
      </div>

      <!-- TAB 3: Paste JSON -->
      <div v-if="importTab === 'json'" class="space-y-3 text-xs">
        <div class="bg-gradient-to-r from-pink-950/40 via-purple-950/30 to-blue-950/40 border border-pink-500/40 p-3 rounded-xl flex items-center justify-between shadow-lg">
          <div>
            <div class="text-white font-bold flex items-center gap-1.5 text-xs">
              <Sparkles class="w-4 h-4 text-pink-400" />
              <span>1-Click Clipboard Import</span>
            </div>
            <p class="text-[11px] text-gray-400 mt-0.5">Have character JSON in your clipboard? Import immediately:</p>
          </div>
          <button
            type="button"
            @click="emit('auto-import-clipboard')"
            :disabled="clipboardAutoImporting"
            class="px-4 py-2 bg-pink-600 hover:bg-pink-500 text-white font-semibold rounded-xl text-xs flex items-center gap-1.5 shadow-md transition-all flex-shrink-0"
          >
            <Loader2 v-if="clipboardAutoImporting" class="w-3.5 h-3.5 animate-spin" />
            <Copy v-else class="w-3.5 h-3.5" />
            <span>Import from Clipboard</span>
          </button>
        </div>

        <div>
          <label class="text-gray-300 block mb-1 font-semibold">Or Paste Raw Character JSON:</label>
          <textarea
            :value="jsonInputText"
            @input="emit('update:jsonInputText', ($event.target as HTMLTextAreaElement).value)"
            rows="6"
            placeholder='Paste TavernCard V2 JSON here: { "name": "Character", "description": "...", ... }'
            class="w-full bg-[#121316] border border-[#2c2e33] focus:border-pink-500/60 rounded-xl p-3 text-white font-mono text-[11px] outline-none select-text custom-scrollbar resize-none"
          ></textarea>
        </div>
      </div>

      <!-- Error Alert -->
      <div v-if="importError" class="p-3 bg-red-950/40 border border-red-800/60 rounded-xl text-xs space-y-2">
        <div class="flex items-center justify-between text-red-300 font-semibold">
          <div class="flex items-center gap-1.5">
            <AlertCircle class="w-4 h-4 text-red-400" />
            <span>Import Notice</span>
          </div>
          <button
            type="button"
            @click="handleCopyError"
            class="px-2 py-0.5 bg-red-900/40 hover:bg-red-900/60 text-red-200 border border-red-700/50 rounded flex items-center gap-1 text-[11px]"
          >
            <Check v-if="importErrorCopied" class="w-3 h-3 text-emerald-400" />
            <Copy v-else class="w-3.5 h-3.5" />
            <span>{{ importErrorCopied ? 'Copied Details!' : 'Copy Error Details' }}</span>
          </button>
        </div>
        <div class="font-mono text-[11px] text-red-200 bg-[#121316] p-2 rounded border border-red-900/40 whitespace-pre-wrap select-text max-h-28 overflow-y-auto custom-scrollbar">
          {{ importError }}
        </div>
      </div>

      <!-- Footer -->
      <div class="flex justify-end gap-2.5 pt-3 border-t border-[#26282d]">
        <button
          type="button"
          @click="emit('close')"
          class="px-4 py-2 rounded-xl bg-[#202126] hover:bg-[#282a31] text-xs text-gray-300 font-medium transition-all"
        >
          Cancel
        </button>

        <button
          v-if="importTab === 'url'"
          type="button"
          @click="emit('import-url')"
          :disabled="isImporting || !cardUrlInput.trim()"
          class="px-5 py-2 rounded-xl bg-pink-600 hover:bg-pink-500 disabled:opacity-40 text-xs text-white font-semibold flex items-center gap-2 transition-all shadow-lg"
        >
          <Loader2 v-if="isImporting" class="w-3.5 h-3.5 animate-spin" />
          <span>{{ isImporting ? 'Downloading Card...' : 'Download & Import' }}</span>
        </button>

        <button
          v-if="importTab === 'json'"
          type="button"
          @click="emit('import-json')"
          :disabled="isImporting || !jsonInputText.trim()"
          class="px-5 py-2 rounded-xl bg-pink-600 hover:bg-pink-500 disabled:opacity-40 text-xs text-white font-semibold flex items-center gap-2 transition-all shadow-lg"
        >
          <Loader2 v-if="isImporting" class="w-3.5 h-3.5 animate-spin" />
          <span>{{ isImporting ? 'Parsing JSON...' : 'Import from JSON' }}</span>
        </button>
      </div>
    </div>
  </div>
</template>
