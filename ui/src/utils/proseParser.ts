import { cleanRoleplayText } from './errorDiagnostics';

export type ProseSpanType = 'dialogue' | 'action' | 'bold' | 'code' | 'thought' | 'ooc' | 'text';

export interface ProseSpan {
  type: ProseSpanType;
  content: string;
  quoteOpen?: string;
  quoteClose?: string;
}

export interface ParsedParagraph {
  spans: ProseSpan[];
  isOocBanner?: boolean;
}

export interface ParsedThought {
  content: string;
  tokenCount: number;
  durationSec?: number;
}

export interface ParsedRoleplayMessage {
  thought?: ParsedThought;
  paragraphs: ParsedParagraph[];
  rawText: string;
}

const BLOCK_OOC_RE = /^(\(\s*OOC:|\[\s*OOC:|\[\s*SCENE:|\[\s*SYSTEM:|\(\()/i;

/**
 * High-performance, streaming-safe AST parser for roleplay prose.
 * Segregates <thought> blocks, spoken dialogue ("..." / “...”), physical action (*...*),
 * bold (**...**), inline code (`...`), OOC commentary ((OOC: ...)), and standard narrative prose.
 */
export function parseRoleplayProse(
  rawInput: string,
  thoughtFallback?: string,
  isStreaming = false
): ParsedRoleplayMessage {
  let text = rawInput || '';
  let extractedThought = (thoughtFallback?.trim() || '').replace(/@ATTIRE:[^\n\r]*/gi, '').trim();

  // 1. Extract all closed <thought> / <think> / <thinking> blocks if present in raw text
  const thoughtRegexGlobal = /<(?:thought|think|thinking)>([\s\S]*?)<\/(?:thought|think|thinking)>/gi;
  const thoughtMatches: string[] = [];
  text = text.replace(thoughtRegexGlobal, (_, inner: string) => {
    const cleaned = inner.replace(/@ATTIRE:[^\n\r]*/gi, '').trim();
    if (cleaned) thoughtMatches.push(cleaned);
    return '';
  });

  // Handle unclosed <thought> / <think> during active streaming
  const openThoughtRegex = /<(?:thought|think|thinking)>([\s\S]*)$/i;
  const openThoughtMatch = text.match(openThoughtRegex);
  if (openThoughtMatch) {
    const cleaned = openThoughtMatch[1].replace(/@ATTIRE:[^\n\r]*/gi, '').trim();
    if (cleaned) thoughtMatches.push(cleaned);
    text = text.replace(openThoughtRegex, '');
  }

  if (!extractedThought && thoughtMatches.length > 0) {
    extractedThought = thoughtMatches.join('\n\n').trim();
  }

  const thoughtObj: ParsedThought | undefined = extractedThought
    ? {
        content: extractedThought,
        tokenCount: Math.max(1, Math.round(extractedThought.length / 3.8)),
      }
    : undefined;

  const cleanText = cleanRoleplayText(text);

  // 2. Split into paragraphs by double newlines
  const rawParagraphs = cleanText.split(/\n{2,}/);
  const parsedParagraphs: ParsedParagraph[] = [];

  for (let pIdx = 0; pIdx < rawParagraphs.length; pIdx++) {
    const trimmedP = rawParagraphs[pIdx].trim();
    if (!trimmedP) continue;

    if (BLOCK_OOC_RE.test(trimmedP) && !trimmedP.includes('\n')) {
      parsedParagraphs.push({
        isOocBanner: true,
        spans: [{ type: 'ooc', content: trimmedP }],
      });
      continue;
    }

    const spans = parseParagraphSpans(trimmedP, isStreaming && pIdx === rawParagraphs.length - 1);
    if (spans.length > 0) {
      parsedParagraphs.push({ spans });
    }
  }

  return {
    thought: thoughtObj,
    paragraphs: parsedParagraphs,
    rawText: rawInput,
  };
}

/**
 * Tokenizes a single paragraph into AST spans:
 * - OOC: ((...)) or (OOC: ...) or [OOC: ...] or [SCENE: ...]
 * - Spoken dialogue: "..." or “...”
 * - Bold: **...**
 * - Actions / Narration: *...*
 * - Inline code: `...`
 * - Default: Normal narrative text
 */
function parseParagraphSpans(para: string, healUnclosed: boolean): ProseSpan[] {
  const spans: ProseSpan[] = [];
  let i = 0;
  const n = para.length;
  let textBuffer = '';

  const flushText = () => {
    if (textBuffer.length > 0) {
      spans.push({ type: 'text', content: textBuffer });
      textBuffer = '';
    }
  };

  while (i < n) {
    const slice5 = para.slice(i, i + 5).toLowerCase();
    const slice7 = para.slice(i, i + 7).toLowerCase();

    // 1. Check for OOC / Scene markers: (OOC: ...), [OOC: ...], [SCENE: ...], (( ... ))
    if (
      slice5 === '(ooc:' ||
      slice5 === '[ooc:' ||
      slice7 === '[scene:' ||
      para.slice(i, i + 2) === '(('
    ) {
      const isSquare = para[i] === '[';
      const isDoubleParen = para.slice(i, i + 2) === '((';
      let closeIndex = -1;

      if (isDoubleParen) {
        closeIndex = para.indexOf('))', i + 2);
        if (closeIndex !== -1) closeIndex += 1;
      } else if (isSquare) {
        closeIndex = para.indexOf(']', i + 5);
      } else {
        closeIndex = para.indexOf(')', i + 5);
      }

      if (closeIndex !== -1) {
        flushText();
        const oocText = para.slice(i, closeIndex + 1);
        spans.push({ type: 'ooc', content: oocText });
        i = closeIndex + 1;
        continue;
      }
    }

    // 2. Check for Spoken Dialogue: "..." or “...”
    const char = para[i];
    if (char === '"' || char === '“') {
      flushText();
      const endQuoteChar = char === '“' ? '”' : '"';
      let endIdx = para.indexOf(endQuoteChar, i + 1);
      if (endIdx === -1 && char === '“') {
        endIdx = para.indexOf('"', i + 1);
      }

      if (endIdx !== -1) {
        const dialogueContent = para.slice(i + 1, endIdx);
        spans.push({
          type: 'dialogue',
          content: dialogueContent,
          quoteOpen: char,
          quoteClose: para[endIdx],
        });
        i = endIdx + 1;
        continue;
      } else {
        const unclosed = para.slice(i + 1);
        spans.push({
          type: 'dialogue',
          content: unclosed,
          quoteOpen: char,
          quoteClose: healUnclosed ? endQuoteChar : '',
        });
        break;
      }
    }

    // 3. Check for Inline Code: `...`
    if (char === '`') {
      const endTick = para.indexOf('`', i + 1);
      if (endTick !== -1) {
        flushText();
        spans.push({ type: 'code', content: para.slice(i + 1, endTick) });
        i = endTick + 1;
        continue;
      }
    }

    // 4. Check for Bold (**...**) or Asterisk Action (*...*)
    if (char === '*') {
      if (i + 1 < n && para[i + 1] === '*') {
        const endBold = para.indexOf('**', i + 2);
        if (endBold !== -1) {
          flushText();
          spans.push({ type: 'bold', content: para.slice(i + 2, endBold) });
          i = endBold + 2;
          continue;
        }
      }

      const endAsterisk = para.indexOf('*', i + 1);
      if (endAsterisk !== -1) {
        flushText();
        const actionContent = para.slice(i + 1, endAsterisk);
        spans.push({ type: 'action', content: actionContent });
        i = endAsterisk + 1;
        continue;
      } else if (healUnclosed || i + 1 < n) {
        flushText();
        const unclosedAction = para.slice(i + 1);
        if (unclosedAction.trim().length > 0) {
          spans.push({ type: 'action', content: unclosedAction });
        } else {
          spans.push({ type: 'text', content: '*' + unclosedAction });
        }
        break;
      }
    }

    textBuffer += char;
    i++;
  }

  flushText();
  return spans;
}
