import type { ErrorDetails } from '../types/roleplay';

const TURN_MARKERS = [
  '<|turn>',
  '<|turn>user',
  '<|turn>model',
  '<start_of_turn>',
  '<end_of_turn>',
  '<|im_start|>',
  '<|im_end|>',
  '<|eot_id|>',
  '<|end_of_text|>',
  '\nUser:',
  '\nuser:',
  '\n[User]:',
];

/**
 * Strips hallucinated turn markers, STATE_PATCH, MEMORY_OP, @ATTIRE directives,
 * and residual thought tags from displayed roleplay prose.
 */
export function cleanRoleplayText(text: string): string {
  if (!text) return '';
  let clean = text;

  for (const marker of TURN_MARKERS) {
    const idx = clean.indexOf(marker);
    if (idx !== -1) {
      clean = clean.substring(0, idx);
    }
  }

  clean = clean.replace(/STATE_PATCH:\s*(?:\[[^\]]*\]|[^\n\r]*)/gi, '');
  clean = clean.replace(/MEMORY_OP:\s*[^\n\r]*/gi, '');
  clean = clean.replace(/@ATTIRE:[^\n\r]*/gi, '');
  clean = clean.replace(/<\/?(?:think|thought|thinking)>/gi, '');
  clean = clean.replace(/["']?font-serif italic text-pink-200\/85["']?>/g, '');

  return clean.trim();
}

/**
 * Diagnoses raw LLM/network errors into user-friendly, actionable troubleshooting guidance.
 */
export function diagnoseRunnerError(rawErr: string, baseUrl: string): {
  headline: string;
  suggestion: string;
  category: 'offline' | 'auth' | 'context' | 'model' | 'timeout' | 'unknown';
} {
  const lower = rawErr.toLowerCase();

  if (
    lower.includes('connect') ||
    lower.includes('refused') ||
    lower.includes('1234') ||
    lower.includes('11434') ||
    lower.includes('tcp') ||
    lower.includes('unreachable') ||
    lower.includes('dns')
  ) {
    return {
      category: 'offline',
      headline: `Cannot reach local LLM server at ${baseUrl}`,
      suggestion:
        'Start LM Studio (Developer tab > Start Server on port 1234), Ollama (port 11434), or koboldcpp, then verify the Base URL in Settings > Generation & API.',
    };
  }

  if (
    lower.includes('token') ||
    lower.includes('invalid_api_key') ||
    lower.includes('401') ||
    lower.includes('403') ||
    lower.includes('unauthorized') ||
    lower.includes('authorization')
  ) {
    return {
      category: 'auth',
      headline: 'Authentication rejected by local LLM server',
      suggestion:
        'Enter your API Bearer Token in Settings > Generation & API, or disable "Require API Token" in LM Studio Server Settings.',
    };
  }

  if (
    lower.includes('context') ||
    lower.includes('kv cache') ||
    lower.includes('n_ctx') ||
    lower.includes('too many tokens') ||
    lower.includes('maximum context')
  ) {
    return {
      category: 'context',
      headline: 'Context window budget exceeded',
      suggestion:
        'Lower "Max New Tokens", increase "Context Budget Ceiling" in Settings (if your VRAM supports it), or branch/start a new timeline.',
    };
  }

  if (lower.includes('404') || lower.includes('not found') || lower.includes('model')) {
    return {
      category: 'model',
      headline: 'Configured model not loaded or unknown',
      suggestion:
        'Load a model in LM Studio / Ollama, then open Settings > Generation & API and click "Scan Models" to select an active model ID.',
    };
  }

  if (lower.includes('timed out') || lower.includes('timeout')) {
    return {
      category: 'timeout',
      headline: 'Inference request timed out',
      suggestion:
        'The model took too long to emit tokens. Try reducing Context Budget or Max New Tokens, or check GPU offload settings in your runner.',
    };
  }

  return {
    category: 'unknown',
    headline: 'Inference error returned by local runner',
    suggestion:
      'Inspect the technical trace below or open System Logs for full request diagnostics.',
  };
}

export function buildErrorDetails(
  action: string,
  endpoint: string,
  model: string,
  rawError: string
): ErrorDetails {
  const diag = diagnoseRunnerError(rawError, endpoint);
  return {
    timestamp: new Date().toISOString(),
    action,
    endpoint,
    model,
    rawError,
    suggestion: diag.suggestion,
    showTechnical: false,
  };
}

export function formatErrorReport(
  err: ErrorDetails,
  characterName: string,
  userName: string
): string {
  return [
    '=======================================================',
    '         OFFLINE ROLEPLAY ENGINE - ERROR REPORT        ',
    '=======================================================',
    `Timestamp:       ${err.timestamp}`,
    `Action:          ${err.action}`,
    `Runner Base URL: ${err.endpoint}`,
    `Active Model:    ${err.model}`,
    `Character:       ${characterName}`,
    `User:            ${userName}`,
    '',
    '--- RAW ERROR DETAILS ---',
    err.rawError,
    '',
    '--- TROUBLESHOOTING SUGGESTIONS ---',
    err.suggestion,
    '',
    '--- SYSTEM ENVIRONMENT ---',
    'OS: Windows 11 x64',
    'Runner Type: LM Studio / Ollama / KoboldCpp (OpenAI-compatible SSE)',
    'Engine: Rust + Tauri v2 (Single-Writer SQLite WAL)',
    '=======================================================',
  ].join('\n');
}
