import { TempoMap } from '../time/tempo-map';
import { CurveType } from '../time/curve-type';
import { formatJavaDouble } from './number-format';
import { replaceAll } from './text';

// Escape Csound macro expansion as well as the string delimiters and control characters.
export function formatCsoundStringLiteral(value: string): string {
  return JSON.stringify(value).replaceAll('$', '\\$');
}

export function processCommandBlocks(input: string): string {
  const lines = input.split('\n');
  const buffer: string[] = [];
  const preBuffer: string[] = [];
  const onceList = new Set<string>();

  let mode: 'search' | 'command' = 'search';
  let command = '';
  let commandArgument: string[] = [];

  for (const line of lines) {
    const trimLine = line.trim();

    if (mode === 'search') {
      if (trimLine.startsWith(';[') && trimLine.endsWith(']{')) {
        command = trimLine.substring(2, trimLine.indexOf(']{'));
        mode = 'command';
        commandArgument = [];
      } else {
        buffer.push(line);
      }
      continue;
    }

    if (trimLine.startsWith(';}')) {
      mode = 'search';
      const commandString = commandArgument.join('\n');
      if (command === 'pre') {
        preBuffer.push(commandString);
      } else if (command === 'once' && !onceList.has(commandString)) {
        onceList.add(commandString);
        buffer.push(commandString);
      }
      continue;
    }

    commandArgument.push(line);
  }

  const output = [...preBuffer, ...buffer].join('\n');
  return output.length > 0 ? `${output}\n` : output;
}

export function preprocessSco(
  input: string,
  totalDur: number,
  renderStartTime: number,
  processingStart: number,
  tempoMapper: TempoMap | null,
): string {
  let temp = replaceAll(input, '<TOTAL_DUR>', formatJavaDouble(totalDur));
  temp = replaceAll(temp, '<PROCESSING_START>', formatJavaDouble(processingStart));
  temp = replaceAll(temp, '<RENDER_START>', formatJavaDouble(renderStartTime));

  if (tempoMapper) {
    temp = replaceAll(
      temp,
      '<RENDER_START_ABSOLUTE>',
      formatJavaDouble(tempoMapper.beatsToSeconds(renderStartTime)),
    );
  } else {
    temp = replaceAll(temp, '<RENDER_START_ABSOLUTE>', formatJavaDouble(renderStartTime));
  }

  return temp;
}

export function getTempoScore(tempoMap: TempoMap, renderStart: number, renderEnd: number): string {
  if (tempoMap.size() === 1) {
    return `t 0 ${formatJavaDouble(tempoMap.getTempo(0))}`;
  }

  if (renderStart > tempoMap.getBeat(tempoMap.size() - 1)) {
    return `t 0 ${formatJavaDouble(tempoMap.getTempo(tempoMap.size() - 1))}`;
  }

  const buffer: string[] = [];
  buffer.push(`t 0 ${formatJavaDouble(getBoundaryTempoForScore(tempoMap, renderStart))}`);

  for (let i = 0; i < tempoMap.size(); i++) {
    const pointBeat = tempoMap.getBeat(i);
    if (pointBeat > renderStart) {
      if (renderEnd < 0 || pointBeat < renderEnd) {
        appendTempoPoint(buffer, tempoMap, i, renderStart);
      } else {
        break;
      }
    }
  }

  if (renderEnd > 0) {
    buffer.push(formatJavaDouble(renderEnd - renderStart));
    buffer.push(formatJavaDouble(getTempoAtSegmentEnd(tempoMap, renderEnd)));
  }

  return `${buffer.join(' ')}\n`;
}

export function scanScoreLineComments(
  text: string,
  inBlockComment = false,
): { text: string; inBlockComment: boolean; hadBlockComment: boolean } {
  let out = '';
  let segmentStart = 0;
  let inBlock = inBlockComment;
  let hadBlockComment = inBlockComment;
  let quoted = false;
  let hasContent = false;
  let i = 0;

  while (i < text.length) {
    if (inBlock) {
      const closeIdx = text.indexOf('*/', i);
      if (closeIdx === -1) {
        return { text: out.trim(), inBlockComment: true, hadBlockComment };
      }
      inBlock = false;
      out += ' ';
      i = closeIdx + 2;
      segmentStart = i;
      continue;
    }

    const ch = text[i];
    const next = text[i + 1];

    if (!quoted && (ch === ';' || (ch === '/' && next === '/') || (!hasContent && ch === 'c'))) {
      out += text.slice(segmentStart, i);
      return { text: out.trim(), inBlockComment: false, hadBlockComment };
    }

    if (!quoted && ch === '/' && next === '*') {
      hadBlockComment = true;
      out += text.slice(segmentStart, i);
      const closeIdx = text.indexOf('*/', i + 2);
      if (closeIdx === -1) {
        return { text: out.trim(), inBlockComment: true, hadBlockComment };
      }
      out += ' ';
      i = closeIdx + 2;
      segmentStart = i;
      continue;
    }

    if (ch > ' ') {
      hasContent = true;
    }

    if (quoted && ch === '\\' && (next === '"' || next === '\\')) {
      i += 2;
      continue;
    }
    if (ch === '"') {
      quoted = !quoted;
    }

    i++;
  }

  if (!inBlock && segmentStart < text.length) {
    out += text.slice(segmentStart);
  }
  return { text: out.trim(), inBlockComment: inBlock, hadBlockComment };
}

export function stripInlineScoreComments(text: string): string {
  return scanScoreLineComments(text, false).text;
}

export function getTempoMapFromScoreText(globalSco: string): TempoMap | null {
  const lines = globalSco.split(/\r?\n/);
  let inBlockComment = false;

  for (const rawLine of lines) {
    const scanned = scanScoreLineComments(rawLine, inBlockComment);
    inBlockComment = scanned.inBlockComment;
    const line = scanned.text;
    if (!line.startsWith('t')) {
      continue;
    }

    const tempoText = line.substring(1).trim();
    if (!tempoText) {
      continue;
    }

    const mapper = TempoMap.createTempoMap(tempoText);
    if (mapper) {
      return mapper;
    }
  }

  return null;
}

function appendTempoPoint(
  buffer: string[],
  tempoMap: TempoMap,
  pointIndex: number,
  renderStart: number,
): void {
  const pointBeat = tempoMap.getBeat(pointIndex);
  const relativeBeat = pointBeat - renderStart;

  if (pointIndex > 0 && tempoMap.getCurveType(pointIndex - 1) === CurveType.CONSTANT) {
    const previousTempo = tempoMap.getTempo(pointIndex - 1);
    const currentTempo = tempoMap.getTempo(pointIndex);
    if (previousTempo !== currentTempo) {
      buffer.push(formatJavaDouble(relativeBeat));
      buffer.push(formatJavaDouble(previousTempo));
    }
  }

  buffer.push(formatJavaDouble(relativeBeat));
  buffer.push(formatJavaDouble(tempoMap.getTempo(pointIndex)));
}

function getTempoAtSegmentEnd(tempoMap: TempoMap, beat: number): number {
  for (let i = 1; i < tempoMap.size(); i++) {
    if (tempoMap.getBeat(i) !== beat) continue;
    // The first point at a step is the end of the incoming segment.
    return tempoMap.getCurveType(i - 1) === CurveType.CONSTANT
      ? tempoMap.getTempo(i - 1)
      : tempoMap.getTempo(i);
  }
  return getBoundaryTempoForScore(tempoMap, beat);
}

/**
 * Computes the instantaneous Csound tempo at a partial-render boundary.
 *
 * Intentional divergence from Java CSDRender.getTempoScore (which calls TempoMap.getTempoAt):
 * Csound `t` ramps interpolate beat duration (60 / BPM) linearly rather than BPM, matching
 * TempoMap.beatsToSeconds. Interpolating beat duration at clipped LINEAR ramp boundaries keeps
 * partial renders in sync with full-project timing, audio seeks, and automation.
 */
function getBoundaryTempoForScore(tempoMap: TempoMap, beat: number): number {
  if (!tempoMap.isEnabled() || tempoMap.size() === 0) {
    return 60;
  }

  if (beat <= tempoMap.getBeat(0)) {
    return tempoMap.getTempo(0);
  }

  let segIndex = 0;
  for (let i = 0; i < tempoMap.size(); i++) {
    if (tempoMap.getBeat(i) <= beat) {
      segIndex = i;
    } else {
      break;
    }
  }

  const currBeat = tempoMap.getBeat(segIndex);
  const currTempo = tempoMap.getTempo(segIndex);
  if (segIndex >= tempoMap.size() - 1 || beat === currBeat) {
    return currTempo;
  }

  if (tempoMap.getCurveType(segIndex) === CurveType.CONSTANT) {
    return currTempo;
  }

  const nextBeat = tempoMap.getBeat(segIndex + 1);
  const nextTempo = tempoMap.getTempo(segIndex + 1);
  const segmentLength = nextBeat - currBeat;
  if (segmentLength <= 0 || currTempo === nextTempo) {
    return currTempo;
  }

  const fraction = (beat - currBeat) / segmentLength;
  const startBeatDuration = 60.0 / currTempo;
  const endBeatDuration = 60.0 / nextTempo;
  const boundaryBeatDuration = startBeatDuration + fraction * (endBeatDuration - startBeatDuration);
  return 60.0 / boundaryBeatDuration;
}

const SCORE_TEMPO_LINE = /^t(?:\s|[+\-.0-9]|$)/;
const SCORE_SECTION_LINE = /^s(?:\s|[+\-.0-9$\[]|$)/;
const LITERAL_SCORE_NUMBER = /^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?$/;

function maskScoreNonCode(text: string): string {
  // Mask in source order and keep offsets for callers that remove the active
  // tempo statement while preserving its surrounding comments.
  const tokens =
    /"(?:\\[\s\S]|[^"\\])*"|\{\{[\s\S]*?\}\}|\/\*[\s\S]*?(?:\*\/|$)|\/\/[^\r\n]*|;[^\r\n]*|c|[\r\n]/g;
  const output: string[] = [];
  let cursor = 0;
  let hasCode = false;
  for (let match = tokens.exec(text); match; match = tokens.exec(text)) {
    const code = text.slice(cursor, match.index);
    output.push(code);
    if (/\S/.test(code)) hasCode = true;
    const token = match[0];
    if (token === '\n' || token === '\r') {
      output.push(token);
      hasCode = false;
    } else if (token === 'c' && !hasCode) {
      // A c statement owns the rest of the line, including any apparent block opener.
      while (tokens.lastIndex < text.length && !/[\r\n]/.test(text[tokens.lastIndex]!)) {
        tokens.lastIndex++;
      }
      output.push(' '.repeat(tokens.lastIndex - match.index));
    } else if (token === 'c') {
      output.push(token);
    } else if (token.startsWith('"') || token.startsWith('{{')) {
      output.push(token[0]! + token.slice(1).replace(/[^\r\n]/g, ' '));
      hasCode = true;
    } else {
      output.push(token.replace(/[^\r\n]/g, ' '));
      if (/[\r\n]/.test(token)) hasCode = false;
    }
    cursor = tokens.lastIndex;
  }
  return output.join('') + text.slice(cursor);
}

function isTempoLine(line: string): boolean {
  return SCORE_TEMPO_LINE.test(line.trimStart());
}

export function removeAudioClipScoreTempo(text: string, firstLine = 0): string {
  const code = maskScoreNonCode(text).split(/\r?\n/);
  return text
    .split(/\r?\n/)
    .flatMap((line, index) => {
      const statement = code[index]!;
      if (index < firstLine || !isTempoLine(statement)) return [line];
      const first = statement.length - statement.trimStart().length;
      const remaining = line.slice(0, first) + line.slice(statement.trimEnd().length);
      return remaining.trim() ? [remaining] : [];
    })
    .join('\n');
}

/**
 * Read a literal Global Score tempo statement when its ordering and scope are provable.
 * Returns null when Score playback cannot establish a single supported clock from the text.
 */
export function readAudioClipScoreTempo(text: string): {
  /** The parsed clock, or a disabled 60 BPM map when the text has no tempo statement. */
  clock: TempoMap;
  /** Verbatim text of the authored statement when present. */
  statement?: string;
} | null {
  return readAudioClipTempoLines(maskScoreNonCode(text).split(/\r?\n/), text.split(/\r?\n/));
}

type AudioClipScoreTempo = NonNullable<ReturnType<typeof readAudioClipScoreTempo>>;

/** Read the clock for generated Score notes, which are appended to the final section. */
export function readFinalAudioClipScoreTempo(text: string): {
  firstLine: number;
  tempo: AudioClipScoreTempo | null;
} {
  const lines = maskScoreNonCode(text).split(/\r?\n/);
  let firstLine = lines.length;
  while (firstLine > 0 && !SCORE_SECTION_LINE.test(lines[firstLine - 1]!.trimStart())) {
    firstLine--;
  }
  if (
    firstLine > 0 &&
    lines.some((rawLine) => {
      const line = rawLine.trim();
      if (/^(?:[#$]|[{}]|[emnrwx](?:\s|[+\-.0-9]|$))/.test(line)) return true;
      if (!SCORE_SECTION_LINE.test(line)) return false;
      const end = line.slice(1).trim();
      return (
        end !== '' &&
        (!LITERAL_SCORE_NUMBER.test(end) || !Number.isFinite(Number(end)) || Number(end) < 0)
      );
    })
  ) {
    // Expansion, loops and jumps can change which section receives the generated notes.
    return { firstLine, tempo: null };
  }
  return {
    firstLine,
    tempo: readAudioClipTempoLines(lines.slice(firstLine), text.split(/\r?\n/).slice(firstLine)),
  };
}

function readAudioClipTempoLines(lines: string[], source: string[]): AudioClipScoreTempo | null {
  const tempoIndex = lines.findIndex(isTempoLine);
  if (
    (tempoIndex >= 0 && lines.slice(tempoIndex + 1).some(isTempoLine)) ||
    lines.some((line) => /^(?:[#$]|[{}]|[aBbemnrsvwx](?:\s|[+\-.0-9]|$))/.test(line.trimStart()))
  )
    return null;
  if (tempoIndex < 0) return { clock: new TempoMap() };
  const tokens = lines[tempoIndex]!.trim().slice(1).trim().split(/\s+/);
  if (
    tokens.length < 2 ||
    tokens.length % 2 ||
    Number(tokens[0]) !== 0 ||
    tokens.some((token) => !LITERAL_SCORE_NUMBER.test(token))
  )
    return null;
  let previousBeat = -1;
  for (let i = 0; i < tokens.length; i += 2) {
    const beat = Number(tokens[i]);
    const tempo = Number(tokens[i + 1]);
    if (!Number.isFinite(beat) || beat < previousBeat || !Number.isFinite(tempo) || tempo <= 0)
      return null;
    previousBeat = beat;
  }
  const clock = TempoMap.createTempoMap(tokens.join(' '));
  return clock ? { clock, statement: source[tempoIndex] } : null;
}

function audioClipTempoAt(clock: TempoMap, beat: number, left: boolean): number {
  for (let i = 0; i + 1 < clock.size(); i++) {
    const from = clock.getBeat(i);
    const to = clock.getBeat(i + 1);
    if (beat < from || (left ? beat > to : beat >= to) || from === to) continue;
    const tempo = clock.getTempo(i);
    if (clock.getCurveType(i) === CurveType.CONSTANT) return tempo;
    // Csound interpolates seconds per beat, so a truncated ramp needs the same period.
    const fraction = (beat - from) / (to - from);
    return 1 / ((1 - fraction) / tempo + fraction / clock.getTempo(i + 1));
  }
  return clock.getTempoAt(beat);
}

export function rebaseAudioClipTempoStatement(clock: TempoMap, start: number, end: number): string {
  if (!clock.isEnabled()) return '';
  const points = [`t 0 ${formatJavaDouble(audioClipTempoAt(clock, start, false))}`];
  for (let i = 0; i < clock.size(); i++) {
    const beat = clock.getBeat(i);
    if (beat > start && (end <= start || beat < end)) appendTempoPoint(points, clock, i, start);
  }
  if (end > start) {
    points.push(
      formatJavaDouble(end - start),
      formatJavaDouble(audioClipTempoAt(clock, end, true)),
    );
  }
  return points.join(' ');
}
