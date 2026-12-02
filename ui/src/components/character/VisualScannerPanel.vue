<script setup lang="ts">
import { ref, computed, watch } from 'vue';
import {
  Sparkles, Eye, Shirt, Fingerprint, RefreshCw, Plus, X,
  CheckCircle2, AlertTriangle, Wand2, Layers, User
} from 'lucide-vue-next';
import { safeInvoke } from '../../utils/tauriBridge';

export type SynthesisMode =
  | 'auto_detect'
  | 'multimodal_vlm'
  | 'hybrid_onnx_and_llm'
  | 'zero_shot_lore_only';

export interface CharacterVisualModel {
  characterId: string;
  characterName: string;
  avatarUrl: string;
  appearanceProse: string;
  wardrobeProse: string;
  itemizedAttire: string[];
  signatureFeatures: string[];
  visualSource: string;
}

const props = defineProps<{
  modelValue: CharacterVisualModel;
  activeModelId: string;
  availableModels?: string[];
}>();

const emit = defineEmits<{
  (e: 'update:modelValue', value: CharacterVisualModel): void;
  (e: 'saved', value: CharacterVisualModel): void;
}>();

const isScanning = ref(false);
const scanError = ref<string | null>(null);
const selectedMode = ref<SynthesisMode>('auto_detect');
const selectedModel = ref<string>('');
const userVisualHint = ref('');
const syncActiveSessions = ref(true);

watch(() => props.availableModels, (models) => {
  if (models && models.length > 0 && !selectedModel.value) {
    const vision = models.find(m => {
      const l = m.toLowerCase();
      return l.includes('omni') || l.includes('vl') || l.includes('vision');
    });
    selectedModel.value = vision || props.activeModelId || models[0];
  }
}, { immediate: true });

const newAttireInput = ref('');
const newFeatureInput = ref('');

const isSparseWarning = computed(() =>
  (props.modelValue.appearanceProse || '').trim().length < 120 ||
  (props.modelValue.itemizedAttire || []).length === 0
);

const sourceBadgeLabel = computed(() => {
  switch (props.modelValue.visualSource) {
    case 'vlm_multimodal': return 'VLM Portrait Scan';
    case 'hybrid_onnx_llm': return 'ONNX Vision + LLM Prose';
    case 'zeroshot_llm': return 'LLM Lore Extrapolation';
    case 'user_manual': return 'Manual Curated';
    default: return 'Raw Card Import';
  }
});

async function runAiVisualScanner() {
  if (isScanning.value) return;
  isScanning.value = true;
  scanError.value = null;

  try {
    const result = await safeInvoke<{
      appearanceProse: string;
      wardrobeProse: string;
      itemizedAttire: string[];
      signatureFeatures: string[];
      visualSource: string;
    }>('cmd_run_visual_scanner', {
      request: {
        characterId: props.modelValue.characterId,
        mode: selectedMode.value,
        userVisualHint: userVisualHint.value.trim() || null,
        syncActiveSessions: syncActiveSessions.value,
        modelId: selectedModel.value || null,
      },
    });

    const updated: CharacterVisualModel = {
      ...props.modelValue,
      appearanceProse: result.appearanceProse,
      wardrobeProse: result.wardrobeProse,
      itemizedAttire: result.itemizedAttire || [],
      signatureFeatures: result.signatureFeatures || [],
      visualSource: result.visualSource,
    };

    emit('update:modelValue', updated);
    emit('saved', updated);
  } catch (err: any) {
    scanError.value = typeof err === 'string' ? err : err?.message || 'Visual synthesis failed';
  } finally {
    isScanning.value = false;
  }
}

function addAttireItem() {
  const clean = newAttireInput.value.trim();
  if (!clean) return;
  const next = [...(props.modelValue.itemizedAttire || []), clean];
  emit('update:modelValue', { ...props.modelValue, itemizedAttire: next, visualSource: 'user_manual' });
  newAttireInput.value = '';
}

function removeAttireItem(index: number) {
  const next = (props.modelValue.itemizedAttire || []).filter((_, i) => i !== index);
  emit('update:modelValue', { ...props.modelValue, itemizedAttire: next, visualSource: 'user_manual' });
}

function addSignatureFeature() {
  const clean = newFeatureInput.value.trim();
  if (!clean) return;
  const next = [...(props.modelValue.signatureFeatures || []), clean];
  emit('update:modelValue', { ...props.modelValue, signatureFeatures: next, visualSource: 'user_manual' });
  newFeatureInput.value = '';
}

function removeSignatureFeature(index: number) {
  const next = (props.modelValue.signatureFeatures || []).filter((_, i) => i !== index);
  emit('update:modelValue', { ...props.modelValue, signatureFeatures: next, visualSource: 'user_manual' });
}
</script>

<template>
  <div class="grid grid-cols-12 gap-6 bg-zinc-950 text-zinc-100 p-5 rounded-2xl border border-zinc-800/90">
    <!-- Left Column (4 cols): Portrait Reference & AI Scanner Control Deck -->
    <div class="col-span-12 lg:col-span-4 space-y-4">
      <div class="relative aspect-[3/4] w-full rounded-xl overflow-hidden border border-zinc-800 shadow-xl bg-zinc-900">
        <img v-if="modelValue.avatarUrl" :src="modelValue.avatarUrl" :alt="modelValue.characterName" class="w-full h-full object-cover" />
        <div v-else class="w-full h-full flex flex-col items-center justify-center text-zinc-600 gap-2">
          <User class="w-14 h-14" />
          <span class="text-xs">No portrait</span>
        </div>

        <!-- Active Visual Fidelity Badge -->
        <div class="absolute top-3 left-3 right-3 flex items-center justify-between gap-2">
          <span
            class="px-2.5 py-1 rounded-full text-[11px] font-semibold backdrop-blur-md border flex items-center gap-1.5"
            :class="isSparseWarning
              ? 'bg-amber-950/85 border-amber-500/50 text-amber-300'
              : 'bg-emerald-950/85 border-emerald-500/50 text-emerald-300'"
          >
            <AlertTriangle v-if="isSparseWarning" class="w-3.5 h-3.5" />
            <CheckCircle2 v-else class="w-3.5 h-3.5" />
            {{ sourceBadgeLabel }}
          </span>
        </div>

        <!-- Scanning Shimmer Overlay -->
        <div
          v-if="isScanning"
          class="absolute inset-0 bg-zinc-950/75 backdrop-blur-sm flex flex-col items-center justify-center p-6 text-center gap-3"
        >
          <RefreshCw class="w-8 h-8 text-violet-400 animate-spin" />
          <div class="text-sm font-semibold text-zinc-100">Synthesizing Anatomy & Attire...</div>
          <p class="text-xs text-zinc-400">
            Extracting physical features, garment cuts, fabrics, and itemized wardrobe via {{ selectedModel || activeModelId || 'LM Studio' }}
          </p>
        </div>
      </div>

      <!-- AI Visual Scanner Controls Card -->
      <div class="p-4 rounded-xl bg-zinc-900/90 border border-zinc-800 space-y-3">
        <div class="flex items-center justify-between">
          <span class="text-xs font-semibold text-violet-300 flex items-center gap-1.5">
            <Wand2 class="w-3.5 h-3.5" /> AI Visual Scanner
          </span>
          <select
            v-model="selectedMode"
            class="bg-zinc-950 border border-zinc-800 rounded-lg px-2 py-1 text-[11px] text-zinc-300 focus:outline-none"
          >
            <option value="auto_detect">Auto (Best Available)</option>
            <option value="multimodal_vlm">VLM Avatar Inspection</option>
            <option value="hybrid_onnx_and_llm">CPU Vision Tags + LLM</option>
            <option value="zero_shot_lore_only">Deep Lore & Greetings</option>
          </select>
        </div>

        <!-- Scanner Model Selector -->
        <div v-if="availableModels && availableModels.length > 0" class="flex items-center justify-between gap-2 pt-1 border-t border-zinc-800">
          <span class="text-[11px] text-zinc-400 font-medium">Vision Model:</span>
          <select
            v-model="selectedModel"
            class="bg-zinc-950 border border-zinc-800 rounded-lg px-2 py-1 text-[11px] text-violet-300 focus:outline-none max-w-[190px] truncate"
          >
            <option v-for="m in availableModels" :key="m" :value="m">
              {{ m }} {{ m.toLowerCase().includes('omni') || m.toLowerCase().includes('vl') ? '👁️ (Vision)' : '' }}
            </option>
          </select>
        </div>

        <div>
          <label class="text-[11px] text-zinc-400 block mb-1">
            Optional Visual Focus Hint (Guide specific avatar details or outfit cuts):
          </label>
          <textarea
            v-model="userVisualHint"
            rows="2"
            placeholder="e.g., Floating golden halo, white skin-tight bodysuit with plunging side cutouts, blue throat gem, fishnet midriff, gold hip chains..."
            class="w-full p-2 rounded-lg bg-zinc-950 border border-zinc-800 text-xs text-zinc-200 placeholder-zinc-600 focus:border-violet-500/60 focus:outline-none"
          />
        </div>

        <label class="flex items-center gap-2 text-xs text-zinc-300 cursor-pointer">
          <input type="checkbox" v-model="syncActiveSessions" class="rounded bg-zinc-950 border-zinc-700 text-violet-600" />
          <span>Sync wardrobe to active chat sessions</span>
        </label>

        <button
          @click="runAiVisualScanner"
          :disabled="isScanning"
          class="w-full py-2.5 px-4 rounded-xl bg-gradient-to-r from-violet-600 to-fuchsia-600 hover:from-violet-500 hover:to-fuchsia-500 disabled:opacity-50 text-white font-semibold text-xs shadow-lg flex items-center justify-center gap-2 transition cursor-pointer"
        >
          <Sparkles class="w-4 h-4" />
          {{ isScanning ? 'Analyzing Portrait & Lore...' : '✨ Auto-Describe Visuals & Attire' }}
        </button>

        <p v-if="scanError" class="text-xs text-rose-400 bg-rose-500/10 border border-rose-500/30 rounded-lg p-2">
          {{ scanError }}
        </p>
      </div>
    </div>

    <!-- Right Column (8 cols): Structured Anatomy, Wardrobe Prose & Itemized Letta Pills -->
    <div class="col-span-12 lg:col-span-8 space-y-5">
      <!-- 1. Permanent Physical Appearance Prose -->
      <div class="space-y-1.5">
        <div class="flex items-center justify-between">
          <label class="text-xs font-semibold text-zinc-200 flex items-center gap-1.5">
            <Eye class="w-3.5 h-3.5 text-sky-400" />
            Physical Anatomy, Face & Physique (Prefix-Locked in System Prompt)
          </label>
          <span class="text-[11px] font-mono text-zinc-500">
            {{ (modelValue.appearanceProse || '').length }} chars
          </span>
        </div>
        <textarea
          :value="modelValue.appearanceProse"
          @input="emit('update:modelValue', { ...modelValue, appearanceProse: ($event.target as HTMLTextAreaElement).value, visualSource: 'user_manual' })"
          rows="4"
          placeholder="Detailed breakdown of complexion, facial features, hair, eyes, bust/physique, and body proportions..."
          class="w-full p-3 rounded-xl bg-zinc-900 border border-zinc-800 text-sm text-zinc-100 leading-relaxed focus:border-violet-500/60 focus:outline-none"
        />
      </div>

      <!-- 2. Canonical Wardrobe & Garment Physics Prose -->
      <div class="space-y-1.5">
        <div class="flex items-center justify-between">
          <label class="text-xs font-semibold text-zinc-200 flex items-center gap-1.5">
            <Layers class="w-3.5 h-3.5 text-violet-400" />
            Wardrobe Prose, Fabrics & Cutout Physics
          </label>
          <span class="text-[11px] font-mono text-zinc-500">
            {{ (modelValue.wardrobeProse || '').length }} chars
          </span>
        </div>
        <textarea
          :value="modelValue.wardrobeProse"
          @input="emit('update:modelValue', { ...modelValue, wardrobeProse: ($event.target as HTMLTextAreaElement).value, visualSource: 'user_manual' })"
          rows="5"
          placeholder="Detailed breakdown of garments, fabric sheen, collars, cutouts, exposure, undergarments, and accessories..."
          class="w-full p-3 rounded-xl bg-zinc-900 border border-zinc-800 text-sm text-zinc-100 leading-relaxed focus:border-violet-500/60 focus:outline-none"
        />
      </div>

      <!-- 3. Itemized Starting Wardrobe (Seeds Letta CoreMemoryState.character_attire) -->
      <div class="p-4 rounded-xl bg-zinc-900/70 border border-zinc-800 space-y-2.5">
        <div class="flex items-center justify-between">
          <label class="text-xs font-semibold text-zinc-200 flex items-center gap-1.5">
            <Shirt class="w-3.5 h-3.5 text-emerald-400" />
            Itemized Wearable Pieces (Tracked Live by Letta Memory During Roleplay)
          </label>
          <span class="text-[11px] text-zinc-400">{{ (modelValue.itemizedAttire || []).length }} items</span>
        </div>

        <div class="flex gap-2">
          <input
            v-model="newAttireInput"
            @keydown.enter.prevent="addAttireItem"
            placeholder="Add discrete garment (e.g., High-cut thong with delicate gold hip chains)..."
            class="flex-1 px-3 py-1.5 rounded-lg bg-zinc-950 border border-zinc-800 text-xs text-zinc-100"
          />
          <button
            @click="addAttireItem"
            class="px-3 py-1.5 rounded-lg bg-zinc-800 hover:bg-zinc-700 text-xs font-medium flex items-center gap-1 cursor-pointer"
          >
            <Plus class="w-3.5 h-3.5" /> Add
          </button>
        </div>

        <div class="flex flex-wrap gap-1.5 pt-1">
          <span
            v-for="(item, idx) in modelValue.itemizedAttire"
            :key="idx"
            class="px-2.5 py-1 rounded-lg bg-violet-500/10 border border-violet-500/30 text-violet-200 text-xs flex items-center gap-1.5"
          >
            {{ item }}
            <button type="button" @click="removeAttireItem(idx)" aria-label="Remove attire item" class="text-violet-400 hover:text-rose-400 cursor-pointer">
              <X class="w-3 h-3" />
            </button>
          </span>
        </div>
      </div>

      <!-- 4. Immutable Signature Visual Markers -->
      <div class="p-4 rounded-xl bg-zinc-900/70 border border-zinc-800 space-y-2.5">
        <label class="text-xs font-semibold text-zinc-200 flex items-center gap-1.5">
          <Fingerprint class="w-3.5 h-3.5 text-amber-400" />
          Signature Physical & Supernatural Markers (Always Active)
        </label>

        <div class="flex gap-2">
          <input
            v-model="newFeatureInput"
            @keydown.enter.prevent="addSignatureFeature"
            placeholder="e.g., Floating golden halo casting a soft glow, Bouncy spun-gold blonde curls..."
            class="flex-1 px-3 py-1.5 rounded-lg bg-zinc-950 border border-zinc-800 text-xs text-zinc-100"
          />
          <button
            @click="addSignatureFeature"
            class="px-3 py-1.5 rounded-lg bg-zinc-800 hover:bg-zinc-700 text-xs font-medium flex items-center gap-1 cursor-pointer"
          >
            <Plus class="w-3.5 h-3.5" /> Add
          </button>
        </div>

        <div class="flex flex-wrap gap-1.5 pt-1">
          <span
            v-for="(feat, idx) in modelValue.signatureFeatures"
            :key="idx"
            class="px-2.5 py-1 rounded-lg bg-amber-500/10 border border-amber-500/30 text-amber-200 text-xs flex items-center gap-1.5"
          >
            {{ feat }}
            <button type="button" @click="removeSignatureFeature(idx)" aria-label="Remove signature feature" class="text-amber-400 hover:text-rose-400 cursor-pointer">
              <X class="w-3 h-3" />
            </button>
          </span>
        </div>
      </div>
    </div>
  </div>
</template>
