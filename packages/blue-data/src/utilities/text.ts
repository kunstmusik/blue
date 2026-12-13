/**
 * Text utilities — string utility functions.
 * Mirrors the Java TextUtilities class.
 */

/**
 * Replace all occurrences of a search string with a replacement string.
 * Simpler and more reliable than regex for literal string replacement.
 */
export function replaceAll(input: string, search: string, replacement: string): string {
  return input.split(search).join(replacement);
}

const OPCODE_REPLACE_REGEX_CACHE = new Map<string, RegExp>();

function getOpcodeBoundaryRegex(from: string): RegExp {
  let pattern = OPCODE_REPLACE_REGEX_CACHE.get(from);
  if (!pattern) {
    if (OPCODE_REPLACE_REGEX_CACHE.size >= 512) {
      OPCODE_REPLACE_REGEX_CACHE.clear();
    }
    const escaped = from.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    pattern = new RegExp(`(^|\\s)${escaped}($|\\s)`, 'g');
    OPCODE_REPLACE_REGEX_CACHE.set(from, pattern);
  }
  pattern.lastIndex = 0;
  return pattern;
}

/**
 * Replace opcode names using Java-compatible whitespace boundary matching.
 * Mirrors TextUtilities.replaceOpcodeNames().
 */
export function replaceOpcodeNames(replacementValues: Map<string, string>, input: string): string {
  let output = input;

  for (const [from, to] of replacementValues) {
    if (!from || from === to) {
      continue;
    }

    output = output.replace(getOpcodeBoundaryRegex(from), `$1${to}$2`);
  }

  return output;
}

// Csound treats comments as separators even inside a declaration. Mask them
// without shifting source positions, along with quoted text that could resemble code.
const globalOrcNonCode =
  /"(?:\\[\s\S]|[^"\\])*"|\{\{[\s\S]*?\}\}|\/\*[\s\S]*?(?:\*\/|$)|\/\/[^\r\n]*|;[^\r\n]*/g;
const globalOrcCallTokens =
  /(?<!\S)([A-Za-z_]\w*)(?!\S)|(?<![\w.$])\b[A-Za-z_]\w*(?=(?::[A-Za-z_]\w*(?:\[\])*)?[ \t]*\()/g;

/**
 * Preserve an instrument Global Orc's explicit forward declarations when
 * Blue renames embedded opcodes during CSD generation.
 */
export function replaceGlobalOrcOpcodeNames(
  replacements: Map<string, string>,
  input: string,
): string {
  if (!input.includes('declare')) return replaceOpcodeNames(replacements, input);
  const activeCode = input.replace(globalOrcNonCode, (token) => token.replace(/[^\r\n]/g, ' '));
  const declared = new Set<string>();
  for (const [, name] of activeCode.matchAll(/^[ \t]*declare[ \t]+([A-Za-z_]\w*)(?=[ \t]*\()/gm)) {
    if (replacements.has(name!)) declared.add(name!);
  }
  if (declared.size === 0) return replaceOpcodeNames(replacements, input);

  const pieces: string[] = [];
  let cursor = 0;
  for (const { 0: name, 1: positional, index } of activeCode.matchAll(globalOrcCallTokens)) {
    const alias = replacements.get(name);
    if (!alias || alias === name || (!positional && !declared.has(name))) continue;
    pieces.push(input.slice(cursor, index), alias);
    cursor = index + name.length;
  }
  pieces.push(input.slice(cursor));
  return pieces.join('');
}

/**
 * Strip a single-line comment from a string.
 * Removes everything from // or ; to end of line.
 */
export function stripSingleLineComments(line: string): string {
  const doubleSlashIdx = line.indexOf('//');
  const semicolonIdx = line.indexOf(';');

  let idx = -1;
  if (doubleSlashIdx !== -1) {
    idx = doubleSlashIdx;
  }
  if (semicolonIdx !== -1 && (idx === -1 || semicolonIdx < idx)) {
    idx = semicolonIdx;
  }

  if (idx === -1) return line;
  return line.substring(0, idx);
}

/**
 * Strip block comments from a string.
 * Removes /* ... * / blocks.
 */
export function stripBlockComments(input: string): string {
  let result = '';
  let inBlock = false;
  let i = 0;

  while (i < input.length) {
    if (!inBlock && input[i] === '/' && input[i + 1] === '*') {
      inBlock = true;
      i += 2;
      continue;
    }
    if (inBlock && input[i] === '*' && input[i + 1] === '/') {
      inBlock = false;
      i += 2;
      continue;
    }
    if (!inBlock) {
      result += input[i];
    }
    i++;
  }

  return result;
}
