import type { AudioClip } from './audio-clip';
import type { TempoMap } from '../../time/tempo-map';
import { CurveType } from '../../time/curve-type';
import type { TimeContext } from '../../time/time-context';
import { TimeDuration } from '../../time/time-duration';

/** Whether a selected AudioClip excerpt traverses source seconds or calibrated project beats. */
export type AudioClipSpeedMode = 'original' | 'sync' | 'repitch';

/** Returns whether a speed mode stretches or repitches an excerpt to follow project tempo. */
export function isSyncedAudioClipMode(
  mode: AudioClipSpeedMode | undefined,
): mode is 'sync' | 'repitch' {
  return mode === 'sync' || mode === 'repitch';
}

/** Authored timing for one traversal from the AudioClip's source start to an exclusive end. */
export interface AudioClipExcerpt {
  /** Original speed, pitch-preserving sync, or tape-style repitch. */
  readonly mode: AudioClipSpeedMode;
  /** Exclusive source end in seconds. */
  readonly endSeconds: number;
  /** Original quarter-note beats per minute. Required for Sync and Re-Pitch. */
  readonly sourceBpm?: number;
}

/** An atomic edit of an AudioClip's musical calibration, source excerpt or timeline edges. */
export type AudioClipTimingEdit =
  | {
      /** Calibrate by the length of the selected interval in beats. */
      kind: 'fitBeats';
      /** Positive quarter-note beat count. */
      beats: number;
      /** Inclusive source start in seconds. */
      startSeconds: number;
      /** Exclusive source end in seconds. */
      endSeconds: number;
      /** Target synced mode; defaults to preserving `'repitch'` or using `'sync'`. */
      mode?: 'sync' | 'repitch';
    }
  | {
      /** Calibrate by the tempo of the recording. */
      kind: 'fitBpm';
      /** Positive source quarter-note beats per minute. */
      bpm: number;
      /** Inclusive source start in seconds. */
      startSeconds: number;
      /** Exclusive source end in seconds. */
      endSeconds: number;
      /** Target synced mode; defaults to preserving `'repitch'` or using `'sync'`. */
      mode?: 'sync' | 'repitch';
    }
  | {
      /** Set the excerpt while retaining its current speed mode and rate. */
      kind: 'excerpt';
      /** Inclusive source start in seconds and the first audible downbeat. */
      startSeconds: number;
      /** Exclusive source end in seconds. */
      endSeconds: number;
    }
  | {
      /** Switch modes using any retained calibration. */
      kind: 'mode';
      /** Requested speed mode. */
      mode: AudioClipSpeedMode;
    }
  | {
      /** Shift the selected material without changing the duration. */
      kind: 'slip';
      /** New inclusive source start in seconds. */
      startSeconds: number;
    }
  | {
      /** Trim or extend the leading edge. */
      kind: 'leftEdge';
      /** Absolute project beat at the new leading edge. */
      beat: number;
    }
  | {
      /** Trim or extend the trailing edge. */
      kind: 'rightEdge';
      /** Absolute project beat at the new trailing edge. */
      beat: number;
    };

/** Computes the typed duration of a bounded {@link AudioClipExcerpt} from `startSeconds`. */
export function excerptDuration(startSeconds: number, excerpt: AudioClipExcerpt): TimeDuration {
  const { endSeconds, sourceBpm, mode } = excerpt;
  if (!Number.isFinite(startSeconds) || startSeconds < 0)
    throw new RangeError('Source start must be a finite nonnegative number of seconds.');
  if (!Number.isFinite(endSeconds) || endSeconds <= startSeconds)
    throw new RangeError('Source end must be finite and later than source start.');
  if (sourceBpm !== undefined && (!Number.isFinite(sourceBpm) || sourceBpm <= 0))
    throw new RangeError('Source BPM must be finite and positive.');

  const seconds = endSeconds - startSeconds;
  if (mode === 'original') return TimeDuration.seconds(seconds);
  if (!isSyncedAudioClipMode(mode) || sourceBpm === undefined)
    throw new RangeError('Sync requires a positive source BPM.');
  const beats = seconds * (sourceBpm / 60);
  if (!Number.isFinite(beats) || beats <= 0)
    throw new RangeError('The calibrated beat length must be finite and positive.');
  return TimeDuration.beats(beats);
}

/** Resulting source start and excerpt from {@link editExcerpt}. */
export interface AudioClipExcerptEditResult {
  /** Inclusive source start in seconds. */
  startSeconds: number;
  /** Updated bounded excerpt, or `undefined` for legacy unbounded playback. */
  excerpt: AudioClipExcerpt | undefined;
}

/** Applies an excerpt or speed-mode edit and returns the resulting source start and excerpt. */
export function editExcerpt(
  startSeconds: number,
  excerpt: AudioClipExcerpt | undefined,
  edit: Exclude<AudioClipTimingEdit, { kind: 'leftEdge' | 'rightEdge' }>,
): AudioClipExcerptEditResult {
  switch (edit.kind) {
    case 'fitBeats':
    case 'fitBpm':
      return {
        startSeconds: edit.startSeconds,
        excerpt: {
          mode: edit.mode ?? (excerpt?.mode === 'repitch' ? 'repitch' : 'sync'),
          endSeconds: edit.endSeconds,
          sourceBpm:
            edit.kind === 'fitBpm'
              ? edit.bpm
              : (edit.beats / (edit.endSeconds - edit.startSeconds)) * 60,
        },
      };
    case 'excerpt':
      return {
        startSeconds: edit.startSeconds,
        excerpt: { ...excerpt, mode: excerpt?.mode ?? 'original', endSeconds: edit.endSeconds },
      };
    case 'mode':
      if (!excerpt && edit.mode !== 'original') throw new RangeError('Fit to Beats first.');
      return { startSeconds, excerpt: excerpt && { ...excerpt, mode: edit.mode } };
    case 'slip':
      return {
        startSeconds: edit.startSeconds,
        excerpt: excerpt && {
          ...excerpt,
          endSeconds: edit.startSeconds + (excerpt.endSeconds - startSeconds),
        },
      };
  }
}

export function sourceDeltaAtEdge(
  context: TimeContext | TempoMap,
  fromBeat: number,
  toBeat: number,
  excerpt?: AudioClipExcerpt,
): number {
  return isSyncedAudioClipMode(excerpt?.mode)
    ? (toBeat - fromBeat) * (60 / excerpt.sourceBpm!)
    : context.beatsToSeconds(toBeat) - context.beatsToSeconds(fromBeat);
}

export function edgeForSourceDelta(
  context: TimeContext | TempoMap,
  fromBeat: number,
  seconds: number,
  excerpt?: AudioClipExcerpt,
): number {
  return isSyncedAudioClipMode(excerpt?.mode)
    ? fromBeat + seconds * (excerpt.sourceBpm! / 60)
    : context.secondsToBeats(Math.max(0, context.beatsToSeconds(fromBeat) + seconds));
}

export function audioClipFadesFit(fadeIn: number, fadeOut: number, seconds: number): boolean {
  return fadeIn + fadeOut <= seconds + Math.max(1e-9, 8 * Number.EPSILON * Math.abs(seconds));
}

export function validateAudioClipFades(fadeIn: number, fadeOut: number, seconds: number): void {
  if (
    ![fadeIn, fadeOut].every((fade) => Number.isFinite(fade) && fade >= 0) ||
    !audioClipFadesFit(fadeIn, fadeOut, seconds)
  ) {
    throw new RangeError('The fades must be nonnegative and fit within the AudioClip pass.');
  }
}

export function getConstantTempo(clock: TempoMap, start: number, end: number): number | null {
  const tempo = clock.getTempoAt(start);
  if (!Number.isFinite(tempo) || tempo <= 0 || !(end > start)) return null;
  if (!clock.isEnabled()) return tempo;
  for (let index = 0; index < clock.size(); index++) {
    const beat = clock.getBeat(index);
    if (beat > start && beat < end && clock.getTempo(index) !== tempo) return null;
    const next = index + 1;
    if (
      next < clock.size() &&
      clock.getCurveType(index) === CurveType.LINEAR &&
      clock.getTempo(index) !== clock.getTempo(next) &&
      Math.max(start, beat) < Math.min(end, clock.getBeat(next))
    )
      return null;
  }
  return tempo;
}

export function getAudioClipPlaybackDurationBeats(
  clip: AudioClip,
  context: TimeContext,
  secondsPerBeat: number,
): number {
  const excerpt = clip.getExcerpt();
  return excerpt?.mode === 'original'
    ? (excerpt.endSeconds - clip.getFileStartTime()) / secondsPerBeat
    : clip.getTimelineDurationBeats(context);
}

export interface AudioClipScoreInterval {
  readonly start: number;
  readonly end: number;
  readonly entry: number;
  readonly exit: number;
}

/** Entry into a half-open, prepared AudioClip pass in project-rate output frames. */
export interface AudioClipRenderedEntry {
  /** Inclusive rendered pass start, relative to its own output buffer. */
  readonly renderedStart: number;
  /** Exclusive end of the prepared pass. */
  readonly renderedEnd: number;
  /** First output frame consumed by this entry. */
  readonly entryFrame: number;
  /** Output frames remaining until the pass end. */
  readonly remainingFrames: number;
  /** Authored fade position in seconds from the beginning of the pass. */
  readonly fadePhaseSeconds: number;
}

/** Maps an output-time entry to native sample frames, or returns `null` at the exclusive end. */
export function getAudioClipRenderedEntry({
  outputSampleRate,
  durationSeconds,
  enteredSeconds,
}: {
  outputSampleRate: number;
  durationSeconds: number;
  enteredSeconds: number;
}): AudioClipRenderedEntry | null {
  if (
    !Number.isSafeInteger(outputSampleRate) ||
    outputSampleRate <= 0 ||
    !Number.isFinite(durationSeconds) ||
    durationSeconds <= 0 ||
    !Number.isFinite(enteredSeconds) ||
    enteredSeconds < 0
  ) {
    throw new RangeError(
      'AudioClip reader timing requires finite positive output settings and a finite entry.',
    );
  }
  const renderedEnd = Math.round(durationSeconds * outputSampleRate);
  const entryFrame = Math.round(enteredSeconds * outputSampleRate);
  if (!Number.isSafeInteger(renderedEnd) || !Number.isSafeInteger(entryFrame)) {
    throw new RangeError('AudioClip reader timing exceeds exact output frame precision.');
  }
  if (entryFrame >= renderedEnd) return null;
  return {
    renderedStart: 0,
    renderedEnd,
    entryFrame,
    remainingFrames: renderedEnd - entryFrame,
    fadePhaseSeconds: enteredSeconds,
  };
}

export function getAudioClipScoreInterval(
  clip: AudioClip,
  context: TimeContext,
  startTime: number,
  endTime: number,
  clock = context.getTempoMap(),
): AudioClipScoreInterval | null {
  const start = clip.getStartTime().toBeats(context);
  const excerpt = clip.getExcerpt();
  const end =
    excerpt?.mode === 'original'
      ? clock.secondsToBeats(
          clock.beatsToSeconds(start) + (excerpt.endSeconds - clip.getFileStartTime()),
        )
      : start + clip.getSubjectiveDuration().toBeats(context);
  const entry = Math.max(start, startTime);
  const exit = endTime > startTime ? Math.min(end, endTime) : end;
  return entry < exit ? { start, end, entry, exit } : null;
}
