<script setup lang="ts">
import { computed } from 'vue';
import { parseRoleplayProse } from '../../utils/proseParser';

const props = withDefaults(
  defineProps<{
    text: string;
    isStreaming?: boolean;
    dialogueColor?: string;
    actionColor?: string;
    textMain?: string;
    paragraphSpacingClass?: string;
    fontSizePx?: number;
    lineHeight?: number;
    fontFamily?: string;
  }>(),
  {
    isStreaming: false,
    dialogueColor: '#f8fafc',
    actionColor: '#f472b6',
    textMain: '#e2e8f0',
    paragraphSpacingClass: 'space-y-3',
    fontSizePx: 15,
    lineHeight: 1.75,
    fontFamily: "'Inter', -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif",
  }
);

const parsed = computed(() => parseRoleplayProse(props.text || '', undefined, props.isStreaming));
</script>

<template>
  <div
    class="select-text transition-colors"
    :class="paragraphSpacingClass"
    :style="{
      fontSize: `${fontSizePx}px`,
      lineHeight: lineHeight,
      fontFamily: fontFamily,
      color: textMain,
    }"
  >
    <template v-for="(para, pIdx) in parsed.paragraphs" :key="pIdx">
      <div
        v-if="para.isOocBanner"
        class="px-3.5 py-2 rounded-xl bg-purple-950/35 border border-purple-500/30 font-mono text-xs text-purple-200 leading-relaxed"
      >
        {{ para.spans[0]?.content }}
      </div>
      <p v-else class="whitespace-pre-wrap">
        <template v-for="(span, sIdx) in para.spans" :key="sIdx">
          <span
            v-if="span.type === 'dialogue'"
            class="font-semibold rounded-sm px-0.5"
            :style="{ color: dialogueColor }"
          >{{ span.quoteOpen || '"' }}{{ span.content }}{{ span.quoteClose ?? '"' }}</span>
          <em
            v-else-if="span.type === 'action'"
            class="italic font-serif"
            :style="{ color: actionColor }"
          >*{{ span.content }}*</em>
          <strong
            v-else-if="span.type === 'bold'"
            class="font-bold text-white"
          >{{ span.content }}</strong>
          <code
            v-else-if="span.type === 'code'"
            class="font-mono text-[0.9em] px-1.5 py-0.5 rounded bg-black/40 border border-white/10 text-pink-300"
          >{{ span.content }}</code>
          <span
            v-else-if="span.type === 'ooc'"
            class="inline-block px-2 py-0.5 rounded bg-purple-950/40 text-purple-300 border border-purple-500/30 text-[11px] font-mono my-0.5"
          >{{ span.content }}</span>
          <span v-else :style="{ color: textMain }">{{ span.content }}</span>
        </template>
      </p>
    </template>
  </div>
</template>
