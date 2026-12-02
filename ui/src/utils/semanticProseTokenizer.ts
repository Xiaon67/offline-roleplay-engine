import { cleanRoleplayText } from './errorDiagnostics';

export type SemanticSpanKind = 'dialogue' | 'action' | 'bold' | 'code' | 'ooc' | 'narrative';

export interface SemanticSpan {
  key: string;
  kind: SemanticSpanKind;
  text: string;
}

export interface SemanticParagraph {
  id: string;
  isOocBlock: boolean;
  isOocBanner: boolean;
  spans: SemanticSpan[];
}

const BLOCK_OOC_PREFIX_RE = /^(\(\s*OOC:|\[\s*OOC:|\[\s*SCENE:|\[\s*SYSTEM:|\(\()/i;
const INLINE_TOKEN_RE = /("[^"\n]+?"|“[^”\n]+?”|\*\*[^*\n]+?\*\*|\*[^*\n]+?\*|`[^`\n]+?`|\(\s*OOC:[^)\n]+?\)|\[\s*(?:OOC|SCENE):[^\]\n]+?\]|\(\([^)\n]+?\)\))/gi;

/**
 * Single-pass, XSS-safe semantic prose tokenizer.
 * Guarantees identical DOM structure and CSS classes during live SSE streaming
 * and after SQLite persistence by auto-healing unclosed delimiters per paragraph.
 */
export function tokenizeSemanticProse(rawText: string, isStreaming = false): SemanticParagraph[] {
  if (!rawText) return [];

  const cleanText = cleanRoleplayText(rawText);
  if (!cleanText) return [];

  const rawParagraphs = cleanText.split(/\n{2,}/);

  return rawParagraphs
    .map((segment, pIndex) => {
      let working = segment;

      // Auto-heal unclosed delimiters on active paragraphs so styling never flickers mid-token
      if (isStreaming || pIndex === rawParagraphs.length - 1) {
        const doubleQuoteCount = (working.match(/["“”]/g) || []).length;
        if (doubleQuoteCount % 2 !== 0) {
          working += working.includes('“') && !working.includes('”') ? '”' : '"';
        }

        const withoutBold = working.replace(/\*\*[^*\n]+?\*\*/g, '');
        const asteriskCount = (withoutBold.match(/\*/g) || []).length;
        if (asteriskCount % 2 !== 0) {
          working += '*';
        }
      }

      const trimmed = working.trim();
      if (!trimmed) return null;

      if (BLOCK_OOC_PREFIX_RE.test(trimmed) && !trimmed.includes('\n')) {
        return {
          id: `para-${pIndex}`,
          isOocBlock: true,
          isOocBanner: true,
          spans: [
            {
              key: `para-${pIndex}-ooc-0`,
              kind: 'ooc',
              text: segment.trim(),
            },
          ],
        };
      }

      const spans: SemanticSpan[] = [];
      INLINE_TOKEN_RE.lastIndex = 0;
      let lastCursor = 0;
      let spanCounter = 0;
      let match: RegExpExecArray | null;

      while ((match = INLINE_TOKEN_RE.exec(working)) !== null) {
        if (match.index > lastCursor) {
          spans.push({
            key: `para-${pIndex}-nav-${spanCounter++}`,
            kind: 'narrative',
            text: working.slice(lastCursor, match.index),
          });
        }

        const token = match[0];
        if (token.startsWith('"') || token.startsWith('“')) {
          spans.push({
            key: `para-${pIndex}-dlg-${spanCounter++}`,
            kind: 'dialogue',
            text: token,
          });
        } else if (token.startsWith('**') && token.endsWith('**')) {
          spans.push({
            key: `para-${pIndex}-bld-${spanCounter++}`,
            kind: 'bold',
            text: token.slice(2, -2),
          });
        } else if (token.startsWith('*')) {
          spans.push({
            key: `para-${pIndex}-act-${spanCounter++}`,
            kind: 'action',
            text: token.slice(1, -1),
          });
        } else if (token.startsWith('`')) {
          spans.push({
            key: `para-${pIndex}-cod-${spanCounter++}`,
            kind: 'code',
            text: token.slice(1, -1),
          });
        } else {
          spans.push({
            key: `para-${pIndex}-ooc-${spanCounter++}`,
            kind: 'ooc',
            text: token,
          });
        }

        lastCursor = INLINE_TOKEN_RE.lastIndex;
      }

      if (lastCursor < working.length) {
        spans.push({
          key: `para-${pIndex}-nav-${spanCounter++}`,
          kind: 'narrative',
          text: working.slice(lastCursor),
        });
      }

      return {
        id: `para-${pIndex}`,
        isOocBlock: false,
        isOocBanner: false,
        spans,
      };
    })
    .filter((p): p is SemanticParagraph => p !== null);
}
