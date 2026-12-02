import { invoke as tauriInvoke } from '@tauri-apps/api/core';

/**
 * Returns true when running inside the Tauri desktop WebView.
 */
export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

/**
 * Safe wrapper around Tauri IPC `invoke`.
 * In Tauri desktop builds, forwards directly to `@tauri-apps/api/core`.
 * In standalone browser preview mode (Vite dev/preview), returns clean empty-state
 * fixtures or offline diagnostics so the UI can be inspected without Tauri.
 */
export async function safeInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (isTauriRuntime()) {
    return tauriInvoke<T>(cmd, args);
  }
  return previewFallback<T>(cmd, args);
}

async function previewFallback<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  switch (cmd) {
    case 'get_runner_status':
      return {
        base_url: 'http://127.0.0.1:1234/v1',
        model_name: 'local-model',
        available_models: [],
        is_online: false,
        connection_error: 'Browser preview mode — Tauri backend & local LLM runner offline.',
      } as unknown as T;

    case 'set_runner_config':
      return {
        base_url: (args?.baseUrl as string) || 'http://127.0.0.1:1234/v1',
        model_name: (args?.modelName as string) || 'local-model',
        available_models: [],
        is_online: false,
      } as unknown as T;

    case 'get_saved_characters':
    case 'get_user_personas':
    case 'get_character_sessions':
    case 'load_session_messages':
    case 'get_lorebooks':
    case 'get_lorebook_entries':
    case 'get_character_lorebooks':
    case 'test_lorebook_activation':
      return [] as unknown as T;

    case 'resolve_active_persona':
      return null as unknown as T;

    case 'get_current_core_memory':
      return {
        current_mood: 'Neutral',
        current_scene_location: 'Starting Scene',
        hidden_character_goal: '',
        character_attire: '',
        user_attire: '',
        garment_slots: [],
        user_garment_slots: [],
        trust_score: 0,
        intimacy_stage: 'Stranger',
        known_user_secrets: [],
        active_promises: [],
      } as unknown as T;

    case 'create_new_session':
      return {
        id: crypto.randomUUID(),
        character_id: String(args?.characterId || ''),
        title: 'New Timeline',
        user_name: String(args?.userName || 'You'),
        message_count: 0,
        last_message_preview: '',
        created_at: Date.now(),
        updated_at: Date.now(),
      } as unknown as T;

    case 'send_chat_turn':
    case 'generate_swipe_turn':
      throw new Error(
        'Inference connection error to http://127.0.0.1:1234/v1/chat/completions: Local LLM server unreachable (preview mode).'
      );

    default:
      return undefined as unknown as T;
  }
}
