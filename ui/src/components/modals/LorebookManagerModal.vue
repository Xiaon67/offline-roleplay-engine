<script setup lang="ts">
import { ref, computed } from 'vue';
import { BookMarked, Plus, Upload, Trash2, Zap, Loader2, X } from 'lucide-vue-next';
import type { Lorebook, LorebookEntry, ActivatedLore } from '../../types/roleplay';

const props = defineProps<{
  show: boolean;
  allLorebooks: Lorebook[];
  selectedLorebook: Lorebook | null;
  lorebookEntries: LorebookEntry[];
  editingEntry: LorebookEntry | null;
  isEditingNewEntry: boolean;
  lorebookTestText: string;
  simulatedActivatedLore: ActivatedLore[];
  isTestingLorebook: boolean;
}>();

const emit = defineEmits<{
  (e: 'close'): void;
  (e: 'create-lorebook'): void;
  (e: 'select-lorebook', book: Lorebook): void;
  (e: 'save-lorebook'): void;
  (e: 'delete-lorebook', id: string): void;
  (e: 'import-json', ev: Event): void;
  (e: 'start-create-entry'): void;
  (e: 'edit-entry', entry: LorebookEntry): void;
  (e: 'save-entry'): void;
  (e: 'delete-entry', id: string): void;
  (e: 'update:lorebookTestText', val: string): void;
  (e: 'test-triggers'): void;
}>();

const lorebookEntryFilter = ref('');
const testSimulatorOpen = ref(false);

const filteredEntries = computed(() => {
  const q = lorebookEntryFilter.value.trim().toLowerCase();
  if (!q) return props.lorebookEntries;
  return props.lorebookEntries.filter(
    (entry) =>
      entry.name.toLowerCase().includes(q) ||
      entry.keys.some((k) => k.toLowerCase().includes(q))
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
    aria-label="World Info & Lorebook Engine"
    class="fixed inset-0 bg-black/80 backdrop-blur-md flex items-center justify-center z-50 p-4 ui-fade-in"
  >
    <div
      class="w-full max-w-5xl h-[85vh] rounded-2xl bg-[#141518] border border-pink-500/40 shadow-2xl flex flex-col overflow-hidden"
      @click.stop
    >
      <!-- Header -->
      <div class="p-4 border-b border-[#252830] flex items-center justify-between bg-[#181a1f] flex-shrink-0">
        <div class="flex items-center gap-2.5">
          <BookMarked class="w-5 h-5 text-pink-400" />
          <div>
            <h3 class="text-sm font-bold text-white flex items-center gap-2">
              <span>World Info & Lorebook Engine</span>
              <span class="text-[10px] px-2 py-0.5 rounded-full bg-pink-500/20 text-pink-300 font-mono font-normal">
                CPU Aho-Corasick
              </span>
            </h3>
            <p class="text-[11px] text-gray-400">
              Create recursive keyword-triggered lore entries or import SillyTavern World Info JSON files.
            </p>
          </div>
        </div>
        <button
          type="button"
          @click="emit('close')"
          aria-label="Close Lorebook Manager"
          class="p-1.5 rounded-xl text-gray-400 hover:text-white hover:bg-[#202228] transition-colors"
        >
          <X class="w-4 h-4" />
        </button>
      </div>

      <!-- Body -->
      <div class="flex-1 flex overflow-hidden">
        <!-- Left Pane -->
        <div class="w-72 border-r border-[#252830] bg-[#101114] flex flex-col justify-between flex-shrink-0">
          <div class="p-3 border-b border-[#202228] space-y-2">
            <button
              type="button"
              @click="emit('create-lorebook')"
              class="w-full py-2 px-3 bg-pink-600 hover:bg-pink-500 text-white rounded-xl text-xs font-semibold flex items-center justify-center gap-1.5 shadow-md transition-all"
            >
              <Plus class="w-3.5 h-3.5" />
              <span>New Lorebook</span>
            </button>

            <label class="w-full py-2 px-3 bg-[#1e2026] hover:bg-[#262832] text-gray-200 border border-[#2e313c] rounded-xl text-xs font-semibold flex items-center justify-center gap-1.5 cursor-pointer transition-colors shadow-sm">
              <Upload class="w-3.5 h-3.5 text-pink-400" />
              <span>Import JSON (SillyTavern)</span>
              <input type="file" accept=".json" class="hidden" @change="emit('import-json', $event)" />
            </label>
          </div>

          <div class="flex-1 overflow-y-auto p-2 space-y-1.5 custom-scrollbar">
            <div v-if="allLorebooks.length === 0" class="py-8 text-center text-xs text-gray-500">
              No lorebooks created yet.
            </div>
            <div
              v-for="b in allLorebooks"
              :key="b.id"
              @click="emit('select-lorebook', b)"
              class="p-2.5 rounded-xl transition-all cursor-pointer flex items-center justify-between gap-2 group"
              :class="
                selectedLorebook?.id === b.id
                  ? 'bg-pink-600/20 border border-pink-500/40 text-white'
                  : 'bg-[#15161a] border border-[#23252c] text-gray-300 hover:bg-[#1b1c22]'
              "
            >
              <div class="min-w-0 flex-1">
                <div class="text-xs font-bold truncate">{{ b.name }}</div>
                <div class="text-[10px] text-gray-500 truncate">{{ b.entry_count }} entries</div>
              </div>
              <button
                type="button"
                @click.stop="emit('delete-lorebook', b.id)"
                class="opacity-0 group-hover:opacity-100 p-1 text-gray-400 hover:text-red-400 transition-opacity"
                title="Delete Lorebook"
              >
                <Trash2 class="w-3.5 h-3.5" />
              </button>
            </div>
          </div>
        </div>

        <!-- Right Pane -->
        <div class="flex-1 flex flex-col overflow-hidden bg-[#141518]">
          <div v-if="!selectedLorebook" class="flex-1 flex items-center justify-center text-xs text-gray-500">
            Select or create a lorebook on the left to manage entries
          </div>
          <div v-else class="flex-1 flex flex-col overflow-hidden">
            <!-- Meta Header -->
            <div class="p-3.5 border-b border-[#252830] bg-[#17181d] flex items-center justify-between gap-4 flex-shrink-0">
              <div class="flex-1 max-w-md space-y-1">
                <input
                  v-model="selectedLorebook.name"
                  @blur="emit('save-lorebook')"
                  class="bg-transparent text-sm font-bold text-white border-b border-transparent focus:border-pink-500 outline-none w-full select-text"
                  placeholder="Lorebook Name"
                />
                <input
                  v-model="selectedLorebook.description"
                  @blur="emit('save-lorebook')"
                  class="bg-transparent text-[11px] text-gray-400 border-b border-transparent focus:border-pink-500 outline-none w-full select-text"
                  placeholder="Collection Description (optional)"
                />
              </div>

              <div class="flex items-center gap-2">
                <button
                  type="button"
                  @click="testSimulatorOpen = !testSimulatorOpen"
                  class="px-3 py-1.5 rounded-lg border text-xs font-semibold flex items-center gap-1.5 transition-all"
                  :class="
                    testSimulatorOpen
                      ? 'bg-pink-600 text-white border-pink-500'
                      : 'bg-[#202228] text-gray-300 hover:text-white border-[#2c2f38]'
                  "
                >
                  <Zap class="w-3.5 h-3.5" :class="testSimulatorOpen ? 'text-white' : 'text-pink-400'" />
                  <span>Test Triggers</span>
                </button>
                <button
                  type="button"
                  @click="emit('start-create-entry')"
                  class="px-3.5 py-1.5 bg-pink-600 hover:bg-pink-500 text-white rounded-lg text-xs font-semibold flex items-center gap-1.5 shadow-sm"
                >
                  <Plus class="w-3.5 h-3.5" />
                  <span>+ Add Entry</span>
                </button>
              </div>
            </div>

            <!-- Test Simulator Drawer -->
            <div v-if="testSimulatorOpen" class="p-3 bg-[#111216] border-b border-pink-500/30 space-y-2 flex-shrink-0">
              <div class="flex items-center justify-between text-xs">
                <span class="font-bold text-pink-300 flex items-center gap-1.5">
                  <Zap class="w-3.5 h-3.5" />
                  <span>Live Keyword Trigger Simulator</span>
                </span>
                <span class="text-[10px] text-gray-400 font-mono">CPU Aho-Corasick Scan</span>
              </div>
              <div class="flex gap-2">
                <textarea
                  :value="lorebookTestText"
                  @input="emit('update:lorebookTestText', ($event.target as HTMLTextAreaElement).value)"
                  rows="2"
                  placeholder="Type or paste sample roleplay dialogue / scene text to test which entries trigger..."
                  class="flex-1 bg-[#18191d] border border-[#2a2d36] rounded-lg p-2 text-xs text-white placeholder-gray-500 outline-none select-text resize-none"
                ></textarea>
                <button
                  type="button"
                  @click="emit('test-triggers')"
                  :disabled="isTestingLorebook"
                  class="px-4 py-2 bg-pink-600 hover:bg-pink-500 disabled:opacity-50 text-white rounded-lg text-xs font-semibold flex items-center gap-1.5 flex-shrink-0"
                >
                  <Loader2 v-if="isTestingLorebook" class="w-3.5 h-3.5 animate-spin" />
                  <span>Simulate Scan</span>
                </button>
              </div>

              <div v-if="simulatedActivatedLore.length > 0" class="flex flex-wrap items-center gap-2 pt-1 text-xs">
                <span class="text-emerald-400 font-semibold text-[11px]">
                  &check; {{ simulatedActivatedLore.length }} Entry(s) Triggered:
                </span>
                <span
                  v-for="al in simulatedActivatedLore"
                  :key="al.entry.id"
                  class="px-2 py-0.5 rounded bg-emerald-950/60 border border-emerald-500/40 text-emerald-300 text-[10px] font-mono flex items-center gap-1"
                >
                  <span>{{ al.entry.name }}</span>
                  <span class="text-emerald-500">~{{ al.token_cost }} tok</span>
                </span>
              </div>
              <div v-else-if="lorebookTestText.trim()" class="text-[11px] text-gray-500 italic">
                No lorebook entries triggered for this text.
              </div>
            </div>

            <!-- Entries List + Entry Editor -->
            <div class="flex-1 flex overflow-hidden">
              <div class="w-80 border-r border-[#252830] bg-[#121316] flex flex-col justify-between flex-shrink-0">
                <div class="p-2.5 border-b border-[#202228]">
                  <input
                    v-model="lorebookEntryFilter"
                    type="text"
                    placeholder="Filter entries by name or key..."
                    class="w-full bg-[#18191d] border border-[#282a32] rounded-lg px-2.5 py-1.5 text-xs text-white placeholder-gray-500 outline-none select-text"
                  />
                </div>

                <div class="flex-1 overflow-y-auto p-2 space-y-1 custom-scrollbar">
                  <div v-if="filteredEntries.length === 0" class="py-8 text-center text-xs text-gray-500">
                    No matching entries.
                  </div>
                  <div
                    v-for="e in filteredEntries"
                    :key="e.id"
                    @click="emit('edit-entry', e)"
                    class="p-2.5 rounded-xl cursor-pointer transition-colors flex items-center justify-between gap-2"
                    :class="
                      editingEntry?.id === e.id
                        ? 'bg-pink-600/20 border border-pink-500/40 text-white'
                        : 'bg-[#16171b] border border-[#23252c] text-gray-300 hover:bg-[#1c1d23]'
                    "
                  >
                    <div class="min-w-0 flex-1">
                      <div class="text-xs font-bold truncate flex items-center gap-1.5">
                        <span>{{ e.name }}</span>
                        <span v-if="e.constant" class="text-[9px] px-1 rounded bg-amber-500/20 text-amber-300">Const</span>
                        <span v-if="!e.enabled" class="text-[9px] px-1 rounded bg-gray-700 text-gray-400">Off</span>
                      </div>
                      <div class="text-[10px] text-gray-400 truncate mt-0.5">
                        Keys: {{ e.keys.join(', ') || 'No keys' }}
                      </div>
                    </div>
                    <span class="text-[10px] text-gray-500 font-mono flex-shrink-0">
                      ~{{ Math.round(e.content.length / 3.8) }}t
                    </span>
                  </div>
                </div>
              </div>

              <!-- Entry Editor -->
              <div class="flex-1 overflow-y-auto p-4 custom-scrollbar bg-[#141518]">
                <div v-if="!editingEntry" class="h-full flex items-center justify-center text-xs text-gray-500">
                  Select an entry on the left to edit or click "+ Add Entry"
                </div>
                <div v-else class="space-y-4 max-w-2xl">
                  <div class="flex items-center justify-between pb-2 border-b border-[#252830]">
                    <h4 class="text-sm font-bold text-white flex items-center gap-2">
                      <span>{{ isEditingNewEntry ? 'New Lore Entry' : 'Edit Lore Entry' }}</span>
                      <span class="text-[10px] text-gray-400 font-mono">ID: {{ editingEntry.id.slice(0, 8) }}</span>
                    </h4>
                    <div class="flex items-center gap-2">
                      <button
                        v-if="!isEditingNewEntry"
                        type="button"
                        @click="emit('delete-entry', editingEntry.id)"
                        class="px-3 py-1.5 rounded-lg bg-red-600/20 hover:bg-red-600 text-red-300 hover:text-white border border-red-500/30 text-xs font-medium"
                      >
                        Delete
                      </button>
                      <button
                        type="button"
                        @click="emit('save-entry')"
                        class="px-4 py-1.5 rounded-lg bg-pink-600 hover:bg-pink-500 text-white text-xs font-semibold shadow-md"
                      >
                        Save Entry
                      </button>
                    </div>
                  </div>

                  <div class="space-y-1">
                    <label class="text-[11px] font-semibold text-gray-300">Entry Name / Title:</label>
                    <input
                      v-model="editingEntry.name"
                      type="text"
                      class="w-full bg-[#18191d] border border-[#2b2d35] rounded-xl px-3 py-2 text-xs text-white outline-none focus:border-pink-500 select-text"
                    />
                  </div>

                  <div class="space-y-1">
                    <label class="text-[11px] font-semibold text-gray-300 flex items-center justify-between">
                      <span>Primary Trigger Keys (comma separated):</span>
                      <span class="text-[10px] text-gray-500 font-mono">Case-insensitive by default</span>
                    </label>
                    <input
                      :value="editingEntry.keys.join(', ')"
                      @input="
                        editingEntry.keys = ($event.target as HTMLInputElement).value
                          .split(',')
                          .map((s) => s.trim())
                          .filter(Boolean)
                      "
                      type="text"
                      class="w-full bg-[#18191d] border border-[#2b2d35] rounded-xl px-3 py-2 text-xs text-white outline-none focus:border-pink-500 select-text"
                    />
                  </div>

                  <div class="space-y-1">
                    <label class="text-[11px] font-semibold text-gray-300">Secondary Filter Keys (optional):</label>
                    <input
                      :value="editingEntry.secondary_keys.join(', ')"
                      @input="
                        editingEntry.secondary_keys = ($event.target as HTMLInputElement).value
                          .split(',')
                          .map((s) => s.trim())
                          .filter(Boolean)
                      "
                      type="text"
                      class="w-full bg-[#18191d] border border-[#2b2d35] rounded-xl px-3 py-2 text-xs text-white outline-none focus:border-pink-500 select-text"
                    />
                  </div>

                  <div class="grid grid-cols-1 sm:grid-cols-2 gap-3 text-xs">
                    <div class="space-y-1">
                      <label class="text-[11px] font-semibold text-gray-300">Selective Logic:</label>
                      <select
                        v-model="editingEntry.selective_logic"
                        class="w-full bg-[#18191d] border border-[#2b2d35] rounded-xl px-3 py-2 text-xs text-white outline-none focus:border-pink-500"
                      >
                        <option value="and_any">AND ANY (Primary + any secondary)</option>
                        <option value="and_all">AND ALL (Primary + all secondaries)</option>
                        <option value="not_any">NOT ANY (Primary + no secondaries)</option>
                        <option value="not_all">NOT ALL (Primary + not all secondaries)</option>
                      </select>
                    </div>

                    <div class="space-y-1">
                      <label class="text-[11px] font-semibold text-gray-300">Prompt Insertion Position:</label>
                      <select
                        v-model="editingEntry.position"
                        class="w-full bg-[#18191d] border border-[#2b2d35] rounded-xl px-3 py-2 text-xs text-white outline-none focus:border-pink-500"
                      >
                        <option value="after_char_defs">After Character Profile (Recommended)</option>
                        <option value="before_char_defs">Before Character Profile</option>
                        <option value="top_of_context">Top of System Prompt</option>
                        <option value="bottom_of_context">Bottom of System Prompt</option>
                      </select>
                    </div>
                  </div>

                  <div class="flex flex-wrap items-center gap-6 pt-1 text-xs text-gray-300">
                    <label class="flex items-center gap-2 cursor-pointer">
                      <input type="checkbox" v-model="editingEntry.enabled" class="rounded accent-pink-600" />
                      <span>Enabled</span>
                    </label>
                    <label class="flex items-center gap-2 cursor-pointer">
                      <input type="checkbox" v-model="editingEntry.constant" class="rounded accent-pink-600" />
                      <span>Constant (Always Active)</span>
                    </label>
                    <label class="flex items-center gap-2 cursor-pointer">
                      <input type="checkbox" v-model="editingEntry.case_sensitive" class="rounded accent-pink-600" />
                      <span>Case Sensitive</span>
                    </label>
                    <label class="flex items-center gap-2 cursor-pointer">
                      <input type="checkbox" v-model="editingEntry.match_whole_words" class="rounded accent-pink-600" />
                      <span>Whole Words</span>
                    </label>
                  </div>

                  <div class="space-y-1">
                    <div class="flex items-center justify-between text-[11px] font-semibold text-gray-300">
                      <span>World Info / Lore Text:</span>
                      <span class="text-pink-300 font-mono">~{{ Math.round(editingEntry.content.length / 3.8) }} tokens</span>
                    </div>
                    <textarea
                      v-model="editingEntry.content"
                      rows="7"
                      placeholder="Write the lore description, facts, rules, or backstory..."
                      class="w-full bg-[#18191d] border border-[#2b2d35] rounded-xl p-3 text-xs text-white placeholder-gray-500 outline-none focus:border-pink-500 select-text font-serif leading-relaxed"
                    ></textarea>
                  </div>
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>
