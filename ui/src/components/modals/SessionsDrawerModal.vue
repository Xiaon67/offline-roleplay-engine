<script setup lang="ts">
import { History, X, Plus, Pencil, Trash2, MessageSquare, FileText, Download } from 'lucide-vue-next';
import type { ChatSessionSummary } from '../../types/roleplay';

defineProps<{
  show: boolean;
  characterName: string;
  sessions: ChatSessionSummary[];
  activeSessionId: string;
}>();

const emit = defineEmits<{
  (e: 'close'): void;
  (e: 'new-chat'): void;
  (e: 'switch-session', s: ChatSessionSummary): void;
  (e: 'rename-session', s: ChatSessionSummary): void;
  (e: 'delete-session', s: ChatSessionSummary): void;
  (e: 'export-chat', fmt: 'txt' | 'json'): void;
}>();

function formatRelativeTime(ts: number): string {
  if (!ts) return '';
  const diffSec = Math.floor((Date.now() - ts) / 1000);
  if (diffSec < 60) return 'Just now';
  const diffMin = Math.floor(diffSec / 60);
  if (diffMin < 60) return `${diffMin}m ago`;
  const diffHours = Math.floor(diffMin / 60);
  if (diffHours < 24) return `${diffHours}h ago`;
  return new Date(ts).toLocaleDateString(undefined, { month: 'short', day: 'numeric' });
}
</script>

<template>
  <div
    v-if="show"
    @click.self="emit('close')"
    @keydown.esc="emit('close')"
    role="dialog"
    aria-modal="true"
    aria-label="Chat Sessions"
    class="fixed inset-0 bg-black/75 backdrop-blur-sm flex items-center justify-center z-50 p-4"
  >
    <div
      class="bg-[#18191d] border border-[#2c2e33] rounded-2xl w-full max-w-2xl p-6 shadow-2xl space-y-4 ui-fade-in flex flex-col max-h-[85vh]"
    >
      <div class="flex justify-between items-center pb-3 border-b border-[#26282d]">
        <div class="flex items-center gap-3">
          <div class="p-2.5 bg-pink-500/10 border border-pink-500/30 rounded-xl">
            <History class="w-5 h-5 text-pink-400" />
          </div>
          <div>
            <h3 class="text-base font-bold text-white flex items-center gap-2">
              <span>Chats with {{ characterName }}</span>
              <span class="text-xs px-2.5 py-0.5 rounded-full bg-[#25272e] text-pink-300 font-mono font-medium border border-[#32353d]">
                {{ sessions.length }} {{ sessions.length === 1 ? 'Session' : 'Sessions' }}
              </span>
            </h3>
            <p class="text-[11px] text-gray-400 mt-0.5">Switch between saved chat timelines or start a fresh one</p>
          </div>
        </div>
        <button
          type="button"
          @click="emit('close')"
          aria-label="Close Sessions"
          class="text-gray-400 hover:text-white p-1"
        >
          <X class="w-4 h-4" />
        </button>
      </div>

      <button
        type="button"
        @click="emit('new-chat')"
        class="w-full py-3 px-4 rounded-xl bg-pink-600 hover:bg-pink-500 text-white font-semibold text-sm flex items-center justify-center gap-2 shadow-lg transition-all"
      >
        <Plus class="w-4 h-4" />
        <span>Start New Chat with {{ characterName }}</span>
      </button>

      <div class="flex-1 overflow-y-auto space-y-2.5 pr-1 custom-scrollbar">
        <div v-if="sessions.length === 0" class="text-center py-10 text-gray-500 text-xs">
          No previous chats found for {{ characterName }}. Start your first chat above!
        </div>

        <div
          v-for="s in sessions"
          :key="s.id"
          @click="emit('switch-session', s)"
          class="p-3.5 rounded-xl border transition-all cursor-pointer relative group flex flex-col gap-1.5"
          :class="
            s.id === activeSessionId
              ? 'bg-pink-950/20 border-pink-500/60 shadow-md ring-1 ring-pink-500/40'
              : 'bg-[#151619] border-[#26282d] hover:bg-[#1c1d22] hover:border-[#383b45]'
          "
        >
          <div class="flex items-center justify-between">
            <div class="flex items-center gap-2 flex-1 mr-2 truncate">
              <span class="text-sm font-semibold truncate" :class="s.id === activeSessionId ? 'text-pink-200' : 'text-gray-200'">
                {{ s.title }}
              </span>
              <span
                v-if="s.id === activeSessionId"
                class="text-[10px] uppercase font-bold tracking-wider px-2 py-0.5 rounded bg-pink-500/20 text-pink-300 border border-pink-500/40 flex-shrink-0"
              >
                Active Chat
              </span>
            </div>

            <div class="flex items-center gap-1 opacity-80 group-hover:opacity-100 flex-shrink-0" @click.stop>
              <button
                type="button"
                @click.stop="emit('rename-session', s)"
                class="p-1 rounded hover:bg-[#25272e] text-gray-400 hover:text-white transition-all"
                title="Rename chat session"
              >
                <Pencil class="w-3.5 h-3.5" />
              </button>
              <button
                type="button"
                @click.stop="emit('delete-session', s)"
                class="p-1 rounded hover:bg-[#25272e] text-gray-400 hover:text-red-400 transition-all"
                title="Delete chat session"
              >
                <Trash2 class="w-3.5 h-3.5" />
              </button>
            </div>
          </div>

          <div class="text-xs text-gray-400 line-clamp-2 select-none italic font-serif">
            {{ s.last_message_preview }}
          </div>

          <div class="flex items-center justify-between text-[11px] text-gray-500 pt-1 border-t border-[#22242a]">
            <span class="flex items-center gap-1 font-mono text-gray-400">
              <MessageSquare class="w-3 h-3 text-pink-400" />
              {{ s.message_count }} {{ s.message_count === 1 ? 'message' : 'messages' }}
            </span>
            <span>{{ formatRelativeTime(s.updated_at) }}</span>
          </div>
        </div>
      </div>

      <div class="flex justify-between items-center pt-2 border-t border-[#26282d]">
        <div class="flex items-center gap-2">
          <button
            type="button"
            @click="emit('export-chat', 'txt')"
            class="px-3 py-1.5 rounded-lg bg-[#202126] hover:bg-[#27282e] text-blue-300 border border-blue-500/30 text-xs font-medium flex items-center gap-1.5"
          >
            <FileText class="w-3.5 h-3.5 text-blue-400" />
            <span>Export TXT</span>
          </button>
          <button
            type="button"
            @click="emit('export-chat', 'json')"
            class="px-3 py-1.5 rounded-lg bg-[#202126] hover:bg-[#27282e] text-purple-300 border border-purple-500/30 text-xs font-medium flex items-center gap-1.5"
          >
            <Download class="w-3.5 h-3.5 text-purple-400" />
            <span>Export JSON</span>
          </button>
        </div>
        <button
          type="button"
          @click="emit('close')"
          class="px-4 py-2 bg-[#202126] hover:bg-[#27282e] text-gray-300 hover:text-white rounded-xl text-xs font-medium"
        >
          Close
        </button>
      </div>
    </div>
  </div>
</template>
