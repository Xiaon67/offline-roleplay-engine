<script setup lang="ts">
import { ref } from 'vue';
import { Users, Plus, User, Check, X } from 'lucide-vue-next';
import type { UserPersona } from '../../types/roleplay';

const props = defineProps<{
  show: boolean;
  personas: UserPersona[];
  activePersona: UserPersona | null;
  editingPersona: UserPersona;
  activeCharacterId: string;
  activeCharacterName: string;
  bindToActiveChar: boolean;
}>();

const emit = defineEmits<{
  (e: 'close'): void;
  (e: 'open-create'): void;
  (e: 'open-edit', persona: UserPersona): void;
  (e: 'select-persona', persona: UserPersona): void;
  (e: 'save-persona'): void;
  (e: 'delete-persona', id: string): void;
  (e: 'update:bindToActiveChar', val: boolean): void;
}>();

const newClothingTag = ref('');
const newTraitTag = ref('');

function addClothingTag() {
  const t = newClothingTag.value.trim();
  if (t && !props.editingPersona.default_clothing.includes(t)) {
    props.editingPersona.default_clothing.push(t);
  }
  newClothingTag.value = '';
}

function removeClothingTag(index: number) {
  props.editingPersona.default_clothing.splice(index, 1);
}

function addTraitTag() {
  const t = newTraitTag.value.trim();
  if (t && !props.editingPersona.personality_traits.includes(t)) {
    props.editingPersona.personality_traits.push(t);
  }
  newTraitTag.value = '';
}

function removeTraitTag(index: number) {
  props.editingPersona.personality_traits.splice(index, 1);
}
</script>

<template>
  <div
    v-if="show"
    @click.self="emit('close')"
    @keydown.esc="emit('close')"
    role="dialog"
    aria-modal="true"
    aria-label="User Persona Management"
    class="fixed inset-0 bg-black/80 backdrop-blur-sm flex items-center justify-center z-50 p-4"
  >
    <div
      class="bg-[#18191d] border border-[#2c2e33] rounded-2xl w-full max-w-4xl p-6 shadow-2xl space-y-4 ui-fade-in flex flex-col max-h-[92vh]"
    >
      <!-- Header -->
      <div class="flex justify-between items-center pb-3 border-b border-[#26282d]">
        <div class="flex items-center gap-3">
          <div class="w-10 h-10 rounded-xl overflow-hidden border border-pink-500/40 bg-pink-950/20 flex items-center justify-center flex-shrink-0">
            <Users class="w-5 h-5 text-pink-400" />
          </div>
          <div>
            <h3 class="text-base font-bold text-white flex items-center gap-2">
              <span>User Persona Management</span>
              <span class="text-[10px] px-2 py-0.5 rounded-full bg-pink-500/20 text-pink-300 border border-pink-500/30 font-medium">
                {{ personas.length }} Personas Saved
              </span>
            </h3>
            <p class="text-[11px] text-gray-400 mt-0.5">
              Switch or customize user personas. Personas dynamically bind to characters or set as global default.
            </p>
          </div>
        </div>
        <button
          type="button"
          @click="emit('close')"
          aria-label="Close Persona Manager"
          class="p-1.5 rounded-lg text-gray-400 hover:text-white hover:bg-[#25262c] transition-all"
        >
          <X class="w-4 h-4" />
        </button>
      </div>

      <!-- Two-column layout -->
      <div class="flex-1 overflow-hidden grid grid-cols-1 md:grid-cols-12 gap-4 text-xs">
        <!-- Left Roster -->
        <div class="md:col-span-4 flex flex-col gap-2 border-r border-[#26282d] pr-3 overflow-y-auto custom-scrollbar">
          <button
            type="button"
            @click="emit('open-create')"
            class="w-full py-2.5 px-3 rounded-xl bg-pink-600/20 hover:bg-pink-600/30 text-pink-300 border border-pink-500/40 font-semibold flex items-center justify-center gap-2 transition-all shadow-sm"
          >
            <Plus class="w-4 h-4 text-pink-400" />
            <span>Create New Persona</span>
          </button>

          <div class="space-y-1.5 mt-2">
            <div
              v-for="p in personas"
              :key="p.id"
              @click="emit('open-edit', p)"
              class="p-2.5 rounded-xl border transition-all cursor-pointer flex items-center justify-between group"
              :class="
                editingPersona.id === p.id
                  ? 'bg-pink-950/30 border-pink-500/60 shadow-md'
                  : 'bg-[#141517] border-[#26282e] hover:border-gray-600'
              "
            >
              <div class="flex items-center gap-2.5 min-w-0">
                <div class="w-8 h-8 rounded-full overflow-hidden bg-pink-950/40 border border-pink-500/30 flex items-center justify-center flex-shrink-0">
                  <img v-if="p.avatar_path" :src="p.avatar_path" class="w-full h-full object-cover" />
                  <User v-else class="w-3.5 h-3.5 text-pink-400" />
                </div>
                <div class="min-w-0">
                  <div class="font-bold text-white truncate flex items-center gap-1.5">
                    <span>{{ p.name }}</span>
                    <span
                      v-if="p.is_default"
                      class="text-[9px] px-1.5 py-0.5 rounded bg-pink-500/20 text-pink-300 border border-pink-500/30 font-mono"
                    >
                      DEFAULT
                    </span>
                  </div>
                  <div class="text-[10px] text-gray-400 truncate">
                    {{ p.pronouns || 'No pronouns' }} &bull; {{ p.gender_identity || 'Unspecified' }}
                  </div>
                </div>
              </div>

              <div class="flex items-center gap-1">
                <button
                  v-if="activePersona?.id !== p.id"
                  type="button"
                  @click.stop="emit('select-persona', p)"
                  class="p-1 rounded hover:bg-[#25262c] text-gray-400 hover:text-emerald-300"
                  title="Select as active persona"
                >
                  <Check class="w-3.5 h-3.5" />
                </button>
                <span v-else class="text-[9px] px-1.5 py-0.5 rounded bg-emerald-950/40 text-emerald-300 font-mono">
                  ACTIVE
                </span>
              </div>
            </div>
          </div>
        </div>

        <!-- Right Editor -->
        <div class="md:col-span-8 flex flex-col gap-3 overflow-y-auto pr-1 custom-scrollbar">
          <div class="grid grid-cols-2 gap-3">
            <div>
              <label class="block text-gray-400 text-[10px] uppercase font-semibold mb-1">Persona Name</label>
              <input
                v-model="editingPersona.name"
                type="text"
                placeholder="e.g. Robin Thorne"
                class="w-full bg-[#121316] border border-[#2c2e33] rounded-xl px-3 py-2 text-white text-xs outline-none focus:border-pink-500/60 select-text"
              />
            </div>

            <div>
              <label class="block text-gray-400 text-[10px] uppercase font-semibold mb-1">Pronouns & Age</label>
              <div class="grid grid-cols-2 gap-2">
                <input
                  v-model="editingPersona.pronouns"
                  type="text"
                  placeholder="they/them..."
                  class="w-full bg-[#121316] border border-[#2c2e33] rounded-xl px-3 py-2 text-white text-xs outline-none focus:border-pink-500/60 select-text"
                />
                <input
                  v-model="editingPersona.age"
                  type="text"
                  placeholder="e.g. 25"
                  class="w-full bg-[#121316] border border-[#2c2e33] rounded-xl px-3 py-2 text-white text-xs outline-none focus:border-pink-500/60 select-text"
                />
              </div>
            </div>
          </div>

          <div class="grid grid-cols-2 gap-3">
            <div>
              <label class="block text-gray-400 text-[10px] uppercase font-semibold mb-1">Gender Identity</label>
              <input
                v-model="editingPersona.gender_identity"
                type="text"
                placeholder="e.g. Female, Male, Non-binary..."
                class="w-full bg-[#121316] border border-[#2c2e33] rounded-xl px-3 py-2 text-white text-xs outline-none focus:border-pink-500/60 select-text"
              />
            </div>
            <div>
              <label class="block text-gray-400 text-[10px] uppercase font-semibold mb-1">Avatar Image URL or Path</label>
              <input
                v-model="editingPersona.avatar_path"
                type="text"
                placeholder="https://... or C:\path\to\image.png"
                class="w-full bg-[#121316] border border-[#2c2e33] rounded-xl px-3 py-2 text-white text-xs outline-none focus:border-pink-500/60 select-text"
              />
            </div>
          </div>

          <div>
            <label class="block text-gray-400 text-[10px] uppercase font-semibold mb-1">
              Physical Appearance & Anatomy (Prefix-Locked in System Prompt)
            </label>
            <textarea
              v-model="editingPersona.physical_appearance"
              rows="3"
              placeholder="Describe hair color, eye shape, height, build, distinguishing marks..."
              class="w-full bg-[#121316] border border-[#2c2e33] rounded-xl p-3 text-white text-xs outline-none focus:border-pink-500/60 leading-relaxed select-text"
            ></textarea>
          </div>

          <div>
            <label class="block text-gray-400 text-[10px] uppercase font-semibold mb-1">
              Default Wardrobe Items (Dynamic Attire Array)
            </label>
            <div class="flex flex-wrap gap-1.5 p-2.5 bg-[#121316] border border-[#2c2e33] rounded-xl min-h-[48px] items-center">
              <span
                v-for="(tag, tIdx) in editingPersona.default_clothing"
                :key="tIdx"
                class="px-2 py-0.5 rounded-lg bg-pink-950/40 text-pink-300 border border-pink-500/30 text-[11px] flex items-center gap-1 font-medium"
              >
                <span>{{ tag }}</span>
                <button type="button" @click="removeClothingTag(tIdx)" class="hover:text-red-300 ml-0.5">&times;</button>
              </span>
              <input
                v-model="newClothingTag"
                @keydown.enter.prevent="addClothingTag"
                type="text"
                placeholder="+ Add item (Press Enter)..."
                class="bg-transparent text-white text-xs outline-none flex-1 min-w-[120px] placeholder-gray-500 select-text"
              />
            </div>
          </div>

          <div>
            <label class="block text-gray-400 text-[10px] uppercase font-semibold mb-1">Personality Traits & Quirks</label>
            <div class="flex flex-wrap gap-1.5 p-2.5 bg-[#121316] border border-[#2c2e33] rounded-xl min-h-[48px] items-center">
              <span
                v-for="(trait, trIdx) in editingPersona.personality_traits"
                :key="trIdx"
                class="px-2 py-0.5 rounded-lg bg-purple-950/40 text-purple-300 border border-purple-500/30 text-[11px] flex items-center gap-1 font-medium"
              >
                <span>{{ trait }}</span>
                <button type="button" @click="removeTraitTag(trIdx)" class="hover:text-red-300 ml-0.5">&times;</button>
              </span>
              <input
                v-model="newTraitTag"
                @keydown.enter.prevent="addTraitTag"
                type="text"
                placeholder="+ Add trait (Press Enter)..."
                class="bg-transparent text-white text-xs outline-none flex-1 min-w-[120px] placeholder-gray-500 select-text"
              />
            </div>
          </div>

          <div class="grid grid-cols-2 gap-3">
            <div>
              <label class="block text-gray-400 text-[10px] uppercase font-semibold mb-1">Speech Style & Tone</label>
              <input
                v-model="editingPersona.speech_style"
                type="text"
                placeholder="e.g. Laconic, sarcastic, poetic..."
                class="w-full bg-[#121316] border border-[#2c2e33] rounded-xl px-3 py-2 text-white text-xs outline-none focus:border-pink-500/60 select-text"
              />
            </div>
            <div>
              <label class="block text-gray-400 text-[10px] uppercase font-semibold mb-1">Backstory & Lore</label>
              <input
                v-model="editingPersona.backstory"
                type="text"
                placeholder="e.g. Ex-mercenary travelling north..."
                class="w-full bg-[#121316] border border-[#2c2e33] rounded-xl px-3 py-2 text-white text-xs outline-none focus:border-pink-500/60 select-text"
              />
            </div>
          </div>

          <div class="pt-2 border-t border-[#26282d] flex items-center justify-between flex-wrap gap-3">
            <div class="flex items-center gap-4">
              <label class="flex items-center gap-2 cursor-pointer text-gray-300 select-none">
                <input type="checkbox" v-model="editingPersona.is_default" class="rounded accent-pink-500" />
                <span>Global Default Persona</span>
              </label>

              <label v-if="activeCharacterId" class="flex items-center gap-2 cursor-pointer text-pink-300 select-none">
                <input
                  type="checkbox"
                  :checked="bindToActiveChar"
                  @change="emit('update:bindToActiveChar', ($event.target as HTMLInputElement).checked)"
                  class="rounded accent-pink-500"
                />
                <span>Bind to {{ activeCharacterName }}</span>
              </label>
            </div>

            <div class="flex items-center gap-2">
              <button
                v-if="editingPersona.id && personas.length > 1"
                type="button"
                @click="emit('delete-persona', editingPersona.id)"
                class="px-3 py-1.5 rounded-xl bg-red-950/30 hover:bg-red-950/60 text-red-300 border border-red-800/40 font-semibold"
              >
                Delete
              </button>
              <button
                type="button"
                @click="emit('save-persona')"
                :disabled="!editingPersona.name.trim()"
                class="px-5 py-2 rounded-xl bg-pink-600 hover:bg-pink-500 disabled:opacity-40 text-white font-bold transition-all shadow-md"
              >
                Save Persona
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>
