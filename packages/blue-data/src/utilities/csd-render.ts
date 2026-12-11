import { TempoMap } from '../time/tempo-map';
import { CurveType } from '../time/curve-type';
import { formatJavaDouble } from './number-format';
import { replaceAll } from './text';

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
): { text: string; inBlockComment: boolean } {
  let out = '';
  let segmentStart = 0;
  let inBlock = inBlockComment;
  let quoted = false;
  let hasContent = false;
  let i = 0;

  while (i < text.length) {
    if (inBlock) {
      const closeIdx = text.indexOf('*/', i);
      if (closeIdx === -1) {
        return { text: out.trim(), inBlockComment: true };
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
      return { text: out.trim(), inBlockComment: false };
    }

    if (!quoted && ch === '/' && next === '*') {
      out += text.slice(segmentStart, i);
      const closeIdx = text.indexOf('*/', i + 2);
      if (closeIdx === -1) {
        return { text: out.trim(), inBlockComment: true };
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
  return { text: out.trim(), inBlockComment: inBlock };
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
    if (tempoMap.getBeat(i) === beat && tempoMap.getCurveType(i - 1) === CurveType.CONSTANT) {
      return tempoMap.getTempo(i - 1);
    }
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
