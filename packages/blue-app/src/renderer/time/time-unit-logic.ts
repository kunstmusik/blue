import type { TimeConversionContext, TimeConversionMeterEntry } from '../../shared/project-editor';
import {
  CurveType,
  TempoMap,
  TempoPoint,
  formatSmpte,
  parseSmpte,
  type AudioClipSpeedMode,
  type AudioClipTimingEdit,
} from '@blue/data';

export type { TimeConversionContext };

export const DEFAULT_PPQ = 960;

export const TIME_BASE_OPTIONS: Array<{ value: string; label: string }> = [
  { value: 'BEATS', label: 'Csound Beats' },
  { value: 'BBT', label: 'BBT (Bar.Beat.Ticks)' },
  { value: 'BBST', label: 'BBST (Bar.Beat.16th.Ticks)' },
  { value: 'BBF', label: 'BBF (Bar.Beat.Fraction, hundredths)' },
  { value: 'TIME', label: 'Time (HH:MM:SS.mmm)' },
  { value: 'SECONDS', label: 'Seconds (decimal)' },
  { value: 'SMPTE', label: 'SMPTE (HH:MM:SS:FF)' },
  { value: 'FRAME', label: 'Sample Frames' },
];

export const COMPACT_TIME_BASE_OPTIONS: Array<{ value: string; label: string }> = [
  { value: 'BEATS', label: 'Beats' },
  { value: 'BBT', label: 'BBT' },
  { value: 'BBST', label: 'BBST' },
  { value: 'BBF', label: 'BBF' },
  { value: 'TIME', label: 'Time' },
  { value: 'SECONDS', label: 'Sec' },
  { value: 'SMPTE', label: 'SMPTE' },
  { value: 'FRAME', label: 'Frame' },
];

export const MUSICAL_TIME_BASES = ['BEATS', 'BBT', 'BBST', 'BBF'] as const;
export const WALLCLOCK_TIME_BASES = ['SECONDS', 'TIME', 'SMPTE', 'FRAME'] as const;

export function getAllowedAudioClipDurationTimeBases(
  excerptMode?: AudioClipSpeedMode,
): readonly string[] | undefined {
  if (!excerptMode) return undefined;
  return excerptMode === 'original' ? WALLCLOCK_TIME_BASES : MUSICAL_TIME_BASES;
}

const tempoMapCache = new WeakMap<TimeConversionContext, TempoMap>();

function getTempoMap(ctx: TimeConversionContext): TempoMap {
  const cached = tempoMapCache.get(ctx);
  if (cached) return cached;

  const map = new TempoMap();
  const points = [...(ctx.tempoPoints ?? [])].sort((a, b) => a.beat - b.beat);
  if (points.length > 0) {
    const first = points[0];
    map.setTempoPoint(
      0,
      first.beat,
      first.tempo,
      first.curveType === 'constant' ? CurveType.CONSTANT : CurveType.LINEAR,
    );
    for (const point of points.slice(1)) {
      map.addTempoPoint(
        new TempoPoint(
          point.beat,
          point.tempo,
          point.curveType === 'constant' ? CurveType.CONSTANT : CurveType.LINEAR,
        ),
      );
    }
  } else {
    map.setTempo(ctx.initialTempo);
  }
  map.setEnabled(ctx.tempoEnabled);
  tempoMapCache.set(ctx, map);
  return map;
}

export function beatsToSeconds(beats: number, ctx: TimeConversionContext): number {
  return getTempoMap(ctx).beatsToSeconds(beats);
}

export function secondsToBeats(seconds: number, ctx: TimeConversionContext): number {
  return getTempoMap(ctx).secondsToBeats(seconds);
}

function beatsPerMeasure(entry: { numBeats: number; beatLength: number }): number {
  return entry.numBeats * (4.0 / entry.beatLength);
}

function beatScale(entry: { numBeats: number; beatLength: number }): number {
  return 4.0 / entry.beatLength;
}

interface MeterEntryInfo {
  entry: TimeConversionMeterEntry;
  startBeat: number;
}

function meterEntryInfoForBeats(beats: number, ctx: TimeConversionContext): MeterEntryInfo | null {
  if (ctx.meterEntries.length === 0 || beats < 0) return null;

  const starts = measureStartBeats(ctx);
  let idx = 0;
  for (let i = ctx.meterEntries.length - 1; i >= 0; i--) {
    if (beats >= starts[i]) {
      idx = i;
      break;
    }
  }

  return {
    entry: ctx.meterEntries[idx],
    startBeat: starts[idx],
  };
}

function meterEntryInfoForBar(bar: number, ctx: TimeConversionContext): MeterEntryInfo | null {
  if (ctx.meterEntries.length === 0 || bar < 1) return null;

  const starts = measureStartBeats(ctx);
  let idx = 0;
  for (let i = ctx.meterEntries.length - 1; i >= 0; i--) {
    if (bar >= ctx.meterEntries[i].measure) {
      idx = i;
      break;
    }
  }

  return {
    entry: ctx.meterEntries[idx],
    startBeat: starts[idx],
  };
}

export function measureStartBeats(ctx: TimeConversionContext): number[] {
  const starts: number[] = [];
  starts[0] = 0;
  for (let i = 1; i < ctx.meterEntries.length; i++) {
    const prev = ctx.meterEntries[i - 1];
    const next = ctx.meterEntries[i];
    starts[i] = starts[i - 1] + (next.measure - prev.measure) * beatsPerMeasure(prev);
  }
  return starts;
}

export function beatsToBBTInternal(
  beats: number,
  ctx: TimeConversionContext,
): { bar: number; beat: number; ticks: number } {
  const entries = ctx.meterEntries;
  if (entries.length === 0 || beats < 0) return { bar: 1, beat: 1, ticks: 0 };

  const starts = measureStartBeats(ctx);
  let idx = 0;
  for (let i = entries.length - 1; i >= 0; i--) {
    if (beats >= starts[i]) {
      idx = i;
      break;
    }
  }

  const entry = entries[idx];
  const bpm = beatsPerMeasure(entry);
  const bs = beatScale(entry);
  const beatsFromEntry = beats - starts[idx];
  const measuresFromEntry = Math.floor(beatsFromEntry / bpm);
  const remaining = beatsFromEntry - measuresFromEntry * bpm;
  const fullBeats = Math.floor(remaining / bs);
  const fractional = remaining - fullBeats * bs;
  let ticks = Math.round((fractional * DEFAULT_PPQ) / bs);
  let beat = fullBeats + 1;
  let bar = entry.measure + measuresFromEntry;

  if (ticks >= DEFAULT_PPQ) {
    ticks = 0;
    beat += 1;
    if (beat > entry.numBeats) {
      beat = 1;
      bar += 1;
    }
  }

  return {
    bar,
    beat,
    ticks,
  };
}

function beatsToBBFInternal(
  beats: number,
  ctx: TimeConversionContext,
): { bar: number; beat: number; fraction: number } {
  const info = meterEntryInfoForBeats(beats, ctx);
  if (!info) return { bar: 1, beat: 1, fraction: 0 };

  const entry = info.entry;
  const bpm = beatsPerMeasure(entry);
  const bs = beatScale(entry);
  const beatsFromEntry = beats - info.startBeat;
  const measuresFromEntry = Math.floor(beatsFromEntry / bpm);
  const remaining = beatsFromEntry - measuresFromEntry * bpm;
  const fullBeats = Math.floor(remaining / bs);
  const fractional = remaining - fullBeats * bs;
  let fraction = Math.round((fractional * 100) / bs);
  let beat = fullBeats + 1;
  let bar = entry.measure + measuresFromEntry;

  if (fraction >= 100) {
    fraction = 0;
    beat += 1;
    if (beat > entry.numBeats) {
      beat = 1;
      bar += 1;
    }
  }

  return { bar, beat, fraction };
}

function durationBeatsToBBF(
  beats: number,
  ctx: TimeConversionContext,
): { bar: number; beat: number; fraction: number } {
  const entry = ctx.meterEntries[0];
  if (!entry || beats < 0) return { bar: 0, beat: 0, fraction: 0 };

  const bpm = beatsPerMeasure(entry);
  const bs = beatScale(entry);
  const bar = Math.floor(beats / bpm);
  const remaining = beats - bar * bpm;
  const beat = Math.floor(remaining / bs);
  const fractional = remaining - beat * bs;
  let fraction = Math.round((fractional * 100) / bs);

  if (fraction >= 100) {
    fraction = 0;
    const nextBeat = beat + 1;
    if (nextBeat >= entry.numBeats) {
      return { bar: bar + 1, beat: 0, fraction };
    }
    return { bar, beat: nextBeat, fraction };
  }

  return { bar, beat, fraction };
}

export function bbtToBeats(
  bar: number,
  beat: number,
  ticks: number,
  ctx: TimeConversionContext,
): number {
  const entries = ctx.meterEntries;
  if (entries.length === 0) return 0;

  const starts = measureStartBeats(ctx);
  let idx = 0;
  for (let i = entries.length - 1; i >= 0; i--) {
    if (bar >= entries[i].measure) {
      idx = i;
      break;
    }
  }

  const entry = entries[idx];
  const bpm = beatsPerMeasure(entry);
  const bs = beatScale(entry);
  const measuresFrom = bar - entry.measure;

  return starts[idx] + measuresFrom * bpm + (beat - 1) * bs + (ticks / DEFAULT_PPQ) * bs;
}

export function formatBeatsValue(beats: number): string {
  const s = beats.toFixed(4);
  return s.replace(/\.?0+$/, '') || '0';
}

export function formatBBT(bar: number, beat: number, ticks: number): string {
  return `${bar}.${beat}.${ticks}`;
}

export function formatBBST(bar: number, beat: number, sixteenth: number, ticks: number): string {
  return `${bar}.${beat}.${sixteenth}.${ticks}`;
}

export function formatBBF(bar: number, beat: number, fraction: number): string {
  return `${bar}.${beat}.${String(fraction).padStart(2, '0')}`;
}

export function formatTime(hours: number, minutes: number, seconds: number, ms: number): string {
  return `${hours}:${String(minutes).padStart(2, '0')}:${String(seconds).padStart(2, '0')}.${String(ms).padStart(3, '0')}`;
}

export function formatSeconds(secs: number): string {
  const s = secs.toFixed(6);
  return s.replace(/\.?0+$/, '') || '0';
}

export function formatSMPTE(secs: number, frameRate: number, dropFrame = false): string {
  return formatSmpte(secs, { frameRate, dropFrame }) ?? '—';
}

export function totalSecondsToTime(secs: number): {
  hours: number;
  minutes: number;
  seconds: number;
  ms: number;
} {
  const totalMs = Math.round(secs * 1000);
  const hours = Math.floor(totalMs / 3600000);
  const remaining = totalMs - hours * 3600000;
  const minutes = Math.floor(remaining / 60000);
  const secMs = remaining - minutes * 60000;
  const seconds = Math.floor(secMs / 1000);
  const ms = secMs - seconds * 1000;
  return { hours, minutes, seconds, ms };
}

export interface TimeUnitFormatOptions {
  readonly referenceStartBeats?: number;
  readonly exactDurationSeconds?: number;
}

export function formatWallClockSeconds(
  secs: number,
  base: string,
  ctx: TimeConversionContext,
): string {
  switch (base) {
    case 'TIME': {
      const t = totalSecondsToTime(secs);
      return formatTime(t.hours, t.minutes, t.seconds, t.ms);
    }
    case 'SECONDS':
      return formatSeconds(secs);
    case 'SMPTE':
      return formatSMPTE(secs, ctx.smpteFrameRate ?? 24, ctx.smpteDropFrame ?? false);
    case 'FRAME':
      return String(Math.round(secs * ctx.sampleRate));
    default:
      return formatSeconds(secs);
  }
}

/** Parses a complete, nonnegative decimal value, with optional scientific notation. */
function parseNonnegativeDecimal(text: string): number | null {
  const trimmed = text.trim();
  if (!/^[+]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?$/i.test(trimmed)) return null;
  const value = Number(trimmed);
  return Number.isFinite(value) ? value : null;
}

function parseUnsignedInteger(text: string): number {
  const trimmed = text.trim();
  return /^\d+$/.test(trimmed) && Number.isSafeInteger(Number(trimmed)) ? Number(trimmed) : NaN;
}

export function parseWallClockSeconds(
  text: string,
  base: string,
  ctx: TimeConversionContext,
): number | null {
  switch (base) {
    case 'TIME': {
      const match = /^(?:(\d+):)?(\d+):(\d{1,2}(?:\.\d+)?)$/.exec(text.trim());
      if (!match) return null;
      const hours = parseUnsignedInteger(match[1] ?? '0');
      const minutes = parseUnsignedInteger(match[2]);
      const seconds = Number(match[3]);
      if (!Number.isFinite(hours + minutes) || (match[1] && minutes >= 60) || seconds >= 60) {
        return null;
      }
      return hours * 3600 + minutes * 60 + seconds;
    }
    case 'SECONDS':
      return parseNonnegativeDecimal(text);
    case 'SMPTE':
      return parseSmpte(text.trim(), {
        frameRate: ctx.smpteFrameRate ?? 24,
        dropFrame: ctx.smpteDropFrame ?? false,
      });
    case 'FRAME': {
      const frames = parseUnsignedInteger(text);
      return Number.isFinite(frames) ? frames / ctx.sampleRate : null;
    }
    default:
      return null;
  }
}

export function formatForBase(
  beats: number,
  base: string,
  ctx: TimeConversionContext,
  durationMode: boolean,
  options?: TimeUnitFormatOptions,
): string {
  switch (base) {
    case 'BEATS':
      return formatBeatsValue(beats);

    case 'BBT': {
      const bbt = beatsToBBTInternal(beats, ctx);
      if (durationMode) {
        return formatBBT(bbt.bar - 1, bbt.beat - 1, bbt.ticks);
      }
      return formatBBT(bbt.bar, bbt.beat, bbt.ticks);
    }

    case 'BBST': {
      const bbt = beatsToBBTInternal(beats, ctx);
      const sixteenthTicks = DEFAULT_PPQ / 4;
      const sixteenth = Math.floor(bbt.ticks / sixteenthTicks) + 1;
      const ticks = bbt.ticks % sixteenthTicks;
      if (durationMode) {
        return formatBBST(bbt.bar - 1, bbt.beat - 1, Math.max(0, sixteenth - 1), ticks);
      }
      return formatBBST(bbt.bar, bbt.beat, Math.min(sixteenth, 4), ticks);
    }

    case 'BBF': {
      if (ctx.meterEntries.length === 0) {
        return durationMode ? '0.0.00' : '1.1.00';
      }

      if (durationMode) {
        const bbf = durationBeatsToBBF(beats, ctx);
        return formatBBF(bbf.bar, bbf.beat, bbf.fraction);
      }

      const bbf = beatsToBBFInternal(beats, ctx);
      return formatBBF(bbf.bar, bbf.beat, bbf.fraction);
    }

    case 'TIME':
    case 'SECONDS':
    case 'SMPTE':
    case 'FRAME': {
      const secs =
        durationMode && options?.exactDurationSeconds !== undefined
          ? options.exactDurationSeconds
          : durationMode && options?.referenceStartBeats !== undefined
            ? beatsToSeconds(options.referenceStartBeats + beats, ctx) -
              beatsToSeconds(options.referenceStartBeats, ctx)
            : beatsToSeconds(beats, ctx);
      return formatWallClockSeconds(secs, base, ctx);
    }

    default:
      return formatBeatsValue(beats);
  }
}

export function parseForBase(
  text: string,
  base: string,
  ctx: TimeConversionContext,
  durationMode: boolean,
  options?: TimeUnitFormatOptions,
): number | null {
  try {
    switch (base) {
      case 'BEATS':
        return parseNonnegativeDecimal(text);

      case 'BBT': {
        const parts = text.split('.');
        if (parts.length < 2 || parts.length > 3) return null;
        const bar = parseUnsignedInteger(parts[0]);
        const beat = parseUnsignedInteger(parts[1]);
        const ticks = parts.length > 2 ? parseUnsignedInteger(parts[2]) : 0;
        if (isNaN(bar) || isNaN(beat) || isNaN(ticks)) return null;
        if (durationMode) {
          return bbtToBeats(bar + 1, beat + 1, ticks, ctx);
        }
        return bbtToBeats(bar, beat, ticks, ctx);
      }

      case 'BBST': {
        const parts = text.split('.');
        if (parts.length < 3 || parts.length > 4) return null;
        const bar = parseUnsignedInteger(parts[0]);
        const beat = parseUnsignedInteger(parts[1]);
        const sixteenth = parseUnsignedInteger(parts[2]);
        const ticks = parts.length > 3 ? parseUnsignedInteger(parts[3]) : 0;
        if (isNaN(bar) || isNaN(beat) || isNaN(sixteenth) || isNaN(ticks)) return null;
        const totalTicks = (durationMode ? sixteenth : sixteenth - 1) * (DEFAULT_PPQ / 4) + ticks;
        if (durationMode) {
          return bbtToBeats(bar + 1, beat + 1, totalTicks, ctx);
        }
        return bbtToBeats(bar, beat, totalTicks, ctx);
      }

      case 'BBF': {
        const parts = text.split('.');
        if (parts.length < 2 || parts.length > 3) return null;
        const bar = parseUnsignedInteger(parts[0]);
        const beat = parseUnsignedInteger(parts[1]);
        const fractionText = parts.length > 2 ? parts[2] : '0';
        if (isNaN(bar) || isNaN(beat)) return null;
        const fraction = parseBbfFraction(fractionText);
        if (!Number.isFinite(fraction)) return null;
        if (durationMode) {
          const entry = ctx.meterEntries[0];
          if (!entry || bar < 0 || beat < 0) return null;
          const bs = beatScale(entry);
          return bar * beatsPerMeasure(entry) + beat * bs + (fraction / 100) * bs;
        }

        const info = meterEntryInfoForBar(bar, ctx);
        if (!info || beat < 1) return null;
        const bs = beatScale(info.entry);
        return (
          info.startBeat +
          (bar - info.entry.measure) * beatsPerMeasure(info.entry) +
          (beat - 1) * bs +
          (fraction / 100) * bs
        );
      }

      case 'TIME':
      case 'SECONDS':
      case 'SMPTE':
      case 'FRAME': {
        const totalSecs = parseWallClockSeconds(text, base, ctx);
        if (totalSecs === null) return null;
        if (durationMode && options?.referenceStartBeats !== undefined) {
          return (
            secondsToBeats(beatsToSeconds(options.referenceStartBeats, ctx) + totalSecs, ctx) -
            options.referenceStartBeats
          );
        }
        return secondsToBeats(totalSecs, ctx);
      }

      default:
        return parseNonnegativeDecimal(text);
    }
  } catch {
    return null;
  }
}

function parseBbfFraction(text: string): number {
  const trimmed = text.trim();
  if (trimmed.length === 0) {
    return 0;
  }

  if (!/^[0-9]+$/.test(trimmed)) {
    return NaN;
  }

  // Java Blue 2.10.2 normalizes any digit string into canonical hundredths.
  // 5 and 50 both become 50, 349 becomes 35, etc.
  const numeric = Number(`0.${trimmed}`);
  if (!Number.isFinite(numeric)) {
    return NaN;
  }

  return Math.round(numeric * 100);
}

export interface AudioClipDurationValidationResult {
  readonly error?: string;
  readonly edit?: AudioClipTimingEdit;
}

function formatBoundedDurationMax(value: number): string {
  return Number(value.toFixed(3)).toString();
}

interface BoundedAudioClipDurationParams {
  fileStartTime: number;
  sourceEndSeconds: number;
  audioDuration: number;
  reverse: boolean;
  fadeIn: number;
  fadeOut: number;
}

function maxBoundedAudioClipDurationSeconds({
  audioDuration,
  fileStartTime,
  reverse,
  sourceEndSeconds,
}: BoundedAudioClipDurationParams): number {
  if (reverse) return sourceEndSeconds;
  return audioDuration > 0 ? Math.max(0, audioDuration - fileStartTime) : Infinity;
}

export function buildValidatedBoundedAudioClipDurationSecondsEdit(
  params: BoundedAudioClipDurationParams & { seconds: number },
): AudioClipDurationValidationResult {
  const { seconds, fileStartTime, sourceEndSeconds, reverse, fadeIn, fadeOut } = params;
  if (!Number.isFinite(seconds) || seconds <= 0) {
    return { error: 'Enter a valid positive duration.' };
  }
  const maxSeconds = maxBoundedAudioClipDurationSeconds(params);
  if (seconds > maxSeconds + 1e-6) {
    return {
      error: `Duration cannot exceed remaining recording (${formatBoundedDurationMax(maxSeconds)} s). Switch to Sync or Re-Pitch and edit Beats to stretch.`,
    };
  }
  const clampedSeconds = Math.min(seconds, maxSeconds);
  if (fadeIn + fadeOut > clampedSeconds + 1e-9) {
    return { error: 'Shorten the fades to fit this duration.' };
  }
  // Keep the playback start fixed and avoid a round trip through the Score clock.
  return {
    edit: {
      kind: 'excerpt',
      startSeconds: reverse ? sourceEndSeconds - clampedSeconds : fileStartTime,
      endSeconds: reverse ? sourceEndSeconds : fileStartTime + clampedSeconds,
    },
  };
}

export function buildValidatedBoundedAudioClipDurationBeatsEdit(
  params: BoundedAudioClipDurationParams & {
    beats: number;
    startBeat: number;
    sourceBpm?: number;
    playbackClock: TimeConversionContext;
  },
): AudioClipDurationValidationResult {
  const {
    beats,
    startBeat,
    fileStartTime,
    sourceEndSeconds,
    audioDuration,
    reverse,
    sourceBpm,
    fadeIn,
    fadeOut,
    playbackClock,
  } = params;
  if (!Number.isFinite(beats) || beats <= 0) {
    return { error: 'Enter a valid positive duration.' };
  }
  const maxSeconds = maxBoundedAudioClipDurationSeconds(params);
  const maxBeats = sourceBpm ? (maxSeconds * sourceBpm) / 60 : Infinity;
  if (beats > maxBeats + 1e-6) {
    return {
      error: `Duration cannot exceed remaining recording (${formatBoundedDurationMax(maxBeats)} beats). Edit Beats to stretch.`,
    };
  }
  const effectiveBeats = Math.min(beats, maxBeats);
  const nextOutputSeconds =
    beatsToSeconds(startBeat + effectiveBeats, playbackClock) -
    beatsToSeconds(startBeat, playbackClock);
  if (fadeIn + fadeOut > nextOutputSeconds + 1e-9) {
    return { error: 'Shorten the fades to fit this duration.' };
  }
  if (reverse && effectiveBeats === maxBeats) {
    return { edit: { kind: 'excerpt', startSeconds: 0, endSeconds: sourceEndSeconds } };
  }
  if (
    !reverse &&
    audioDuration > 0 &&
    sourceBpm &&
    fileStartTime + (beats * 60) / sourceBpm > audioDuration
  ) {
    return {
      edit: {
        kind: 'excerpt',
        startSeconds: fileStartTime,
        endSeconds: audioDuration,
      },
    };
  }
  return { edit: { kind: 'rightEdge', beat: startBeat + effectiveBeats } };
}
