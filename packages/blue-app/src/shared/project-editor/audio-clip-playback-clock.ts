import {
  getClipPlaybackTempo,
  isSyncedAudioClipMode,
  readAudioClipScoreTempo,
  TempoMap,
  TimeContext,
  type AudioClipExcerpt,
  type BlueData,
} from '@blue/data';
import type { ScoreObjectEditorTargetSnapshot } from './contract';

/** Launcher reader mode corresponding to an audible AudioClip revision. */
export type ClipAudioReaderMode =
  | 'direct-excerpt'
  | 'direct-legacy'
  | 'prepared-excerpt'
  | 'prepared-legacy';

/** Verified media, authored clip, and engine phase inputs for source playhead mapping. */
export interface ClipAudioSourceMappingInput {
  /** Output phase within the current audible cycle in output frames (`0 <= phaseFrames < cycleFrames`). */
  readonly phaseFrames: number;
  /** Positive audible cycle duration in output frames. */
  readonly cycleFrames?: number;
  /** Actual prepared derivative length in output frames. */
  readonly preparedOutputFrames?: number;
  /** Engine output sample rate in Hz. */
  readonly outputSampleRate: number;
  /** Verified original media sample rate in Hz. */
  readonly sourceSampleRate: number;
  /** Verified original media frame count (optional when `sourceDuration` is provided). */
  readonly sourceFrames?: number;
  /** Verified original media duration in seconds (optional when `sourceFrames` is provided). */
  readonly sourceDuration?: number;
  /** Authored AudioClip `fileStartTime` in source seconds. */
  readonly fileStartTime: number;
  /** Authored AudioClip excerpt, or `undefined` for legacy unbounded clips. */
  readonly excerpt?: Pick<AudioClipExcerpt, 'mode' | 'endSeconds'>;
  /** Legacy file-loop flag (`AudioClip.isLooping()`). Ignored when `excerpt` is present. */
  readonly looping?: boolean;
  /** Whether playback direction is reversed. */
  readonly reverse?: boolean;
  /** Effective pitch ratio (`1` for unity or repitch). Used only when `prepared` is omitted. */
  readonly pitchRatio?: number;
  /** Whether the launcher played a host-prepared derivative instead of streaming the original file. */
  readonly prepared?: boolean;
}

/** Mapped source position within the verified original recording. */
export interface ClipAudioSourcePosition {
  /** Launcher reader mode used to compute this position. */
  readonly mode: ClipAudioReaderMode;
  /** Source position in seconds within the original recording. */
  readonly seconds: number;
  /** Source position in frames within the original recording. */
  readonly frame: number;
}

function wrapSourceSeconds(seconds: number, duration: number): number {
  let wrapped = seconds % duration;
  if (wrapped < 0) wrapped += duration;
  if (wrapped >= duration || Object.is(wrapped, -0)) wrapped = 0;
  return wrapped;
}

function resolvePositiveDuration(
  sourceDuration: number | undefined,
  sourceFrames: number | undefined,
  sourceSampleRate: number,
): number | undefined | null {
  if (sourceDuration !== undefined && (!Number.isFinite(sourceDuration) || sourceDuration <= 0)) {
    return null;
  }
  if (sourceFrames !== undefined && (!Number.isSafeInteger(sourceFrames) || sourceFrames <= 0)) {
    return null;
  }
  return (
    sourceDuration ?? (sourceFrames !== undefined ? sourceFrames / sourceSampleRate : undefined)
  );
}

/** Determine which of the four launcher reader modes applies, or `null` if inputs conflict. */
export function resolveClipAudioReaderMode(
  input: Pick<ClipAudioSourceMappingInput, 'excerpt' | 'prepared' | 'reverse' | 'pitchRatio'>,
): ClipAudioReaderMode | null {
  const { excerpt, prepared, reverse = false, pitchRatio } = input;
  if (pitchRatio !== undefined && (!Number.isFinite(pitchRatio) || pitchRatio <= 0)) {
    return null;
  }
  const hasNonUnityPitch = pitchRatio !== undefined && pitchRatio !== 1;
  if (excerpt) {
    const inferredPrepared = isSyncedAudioClipMode(excerpt.mode) || reverse || hasNonUnityPitch;
    if (prepared === false && inferredPrepared) return null;
    if (prepared ?? inferredPrepared) return 'prepared-excerpt';
    return excerpt.mode === 'original' ? 'direct-excerpt' : null;
  }
  const inferredPrepared = reverse || hasNonUnityPitch;
  if (prepared === false && inferredPrepared) return null;
  return (prepared ?? inferredPrepared) ? 'prepared-legacy' : 'direct-legacy';
}

/** Map a sounding AudioClip's output phase to its verified original source seconds and frame. */
export function mapClipOutputPhaseToSourcePosition(
  input: ClipAudioSourceMappingInput,
): ClipAudioSourcePosition | null {
  const {
    phaseFrames,
    cycleFrames,
    preparedOutputFrames,
    outputSampleRate,
    sourceSampleRate,
    sourceFrames,
    sourceDuration,
    fileStartTime,
    excerpt,
    looping = false,
    reverse = false,
  } = input;

  if (
    !Number.isFinite(phaseFrames) ||
    phaseFrames < 0 ||
    !Number.isFinite(outputSampleRate) ||
    outputSampleRate <= 0 ||
    !Number.isFinite(sourceSampleRate) ||
    sourceSampleRate <= 0 ||
    !Number.isFinite(fileStartTime) ||
    fileStartTime < 0
  ) {
    return null;
  }
  if (
    cycleFrames !== undefined &&
    (!Number.isFinite(cycleFrames) || cycleFrames <= 0 || phaseFrames >= cycleFrames)
  ) {
    return null;
  }
  if (
    preparedOutputFrames !== undefined &&
    (!Number.isFinite(preparedOutputFrames) || preparedOutputFrames <= 0)
  ) {
    return null;
  }

  const resolvedDuration = resolvePositiveDuration(sourceDuration, sourceFrames, sourceSampleRate);
  if (resolvedDuration === null) return null;

  const mode = resolveClipAudioReaderMode(input);
  if (!mode) return null;

  if (mode === 'direct-excerpt') {
    if (!excerpt || !Number.isFinite(excerpt.endSeconds) || excerpt.endSeconds <= fileStartTime) {
      return null;
    }
    const p5 = Math.round(fileStartTime * sourceSampleRate) / sourceSampleRate;
    if (p5 < 0 || p5 >= excerpt.endSeconds) return null;
    const pos = p5 + phaseFrames / outputSampleRate;
    if (pos < p5 || pos >= excerpt.endSeconds) return null;
    if (resolvedDuration !== undefined && pos >= resolvedDuration) return null;
    return { mode, seconds: pos, frame: pos * sourceSampleRate };
  }

  if (mode === 'prepared-excerpt') {
    if (!excerpt || !Number.isFinite(excerpt.endSeconds) || excerpt.endSeconds <= fileStartTime) {
      return null;
    }
    const effectiveOutputFrames = preparedOutputFrames ?? cycleFrames;
    if (
      effectiveOutputFrames === undefined ||
      !Number.isFinite(effectiveOutputFrames) ||
      effectiveOutputFrames <= 0 ||
      phaseFrames >= effectiveOutputFrames
    ) {
      return null;
    }
    const sourceInFrame = Math.round(fileStartTime * sourceSampleRate);
    const sourceOutFrame = Math.round(excerpt.endSeconds * sourceSampleRate);
    if (
      !Number.isSafeInteger(sourceInFrame) ||
      !Number.isSafeInteger(sourceOutFrame) ||
      sourceInFrame < 0 ||
      sourceInFrame >= sourceOutFrame
    ) {
      return null;
    }
    const maxFrames =
      sourceFrames ??
      (resolvedDuration !== undefined
        ? Math.round(resolvedDuration * sourceSampleRate)
        : undefined);
    if (maxFrames !== undefined && sourceOutFrame > maxFrames) return null;

    const sourceFrameCount = sourceOutFrame - sourceInFrame;
    const fraction = phaseFrames / effectiveOutputFrames;
    const frame = reverse
      ? Math.max(sourceInFrame, sourceOutFrame - 1 - fraction * sourceFrameCount)
      : sourceInFrame + fraction * sourceFrameCount;
    return { mode, seconds: frame / sourceSampleRate, frame };
  }

  if (resolvedDuration === undefined) return null;

  if (mode === 'prepared-legacy') {
    const lastSourceFrame = (sourceFrames ?? Math.round(resolvedDuration * sourceSampleRate)) - 1;
    const outputFrame = fileStartTime * outputSampleRate + phaseFrames;
    if (
      preparedOutputFrames === undefined ||
      lastSourceFrame < 0 ||
      !Number.isFinite(outputFrame)
    ) {
      return null;
    }
    if (!looping && outputFrame >= preparedOutputFrames) return null;
    // The legacy reader seeks and wraps in the derivative at the engine's sample rate.
    const playedFrame = looping ? outputFrame % preparedOutputFrames : outputFrame;
    const traversed = Math.min(
      lastSourceFrame,
      (playedFrame * sourceSampleRate) / outputSampleRate,
    );
    const frame = reverse ? lastSourceFrame - traversed : traversed;
    return { mode, seconds: frame / sourceSampleRate, frame };
  }

  const rawPos = fileStartTime + phaseFrames / outputSampleRate;
  const playedSeconds = looping ? wrapSourceSeconds(rawPos, resolvedDuration) : rawPos;
  if (!looping && (playedSeconds < 0 || playedSeconds >= resolvedDuration)) return null;

  return {
    mode,
    seconds: playedSeconds,
    frame: playedSeconds * sourceSampleRate,
  };
}

/** Map a sounding AudioClip's output phase to seconds within the verified original recording, or `null` when hidden. */
export function mapClipOutputPhaseToSourceSeconds(
  input: ClipAudioSourceMappingInput,
): number | null {
  return mapClipOutputPhaseToSourcePosition(input)?.seconds ?? null;
}

/** Map a sounding AudioClip's output phase to frames within the verified original recording, or `null` when hidden. */
export function mapClipOutputPhaseToSourceFrame(input: ClipAudioSourceMappingInput): number | null {
  return mapClipOutputPhaseToSourcePosition(input)?.frame ?? null;
}

/** Resolve the clock that determines audible AudioClip durations when the project map is disabled. */
export function resolveAudioClipTimeContext(
  data: BlueData,
  ownerKind: ScoreObjectEditorTargetSnapshot['ownerKind'],
): TimeContext {
  const context = data.getScore().getTimeContext();
  if (context.getTempoMap().isEnabled()) return context;

  let clock: TempoMap | undefined;
  if (ownerKind === 'timeline') {
    const authored = readAudioClipScoreTempo(data.getGlobalOrcSco().getGlobalSco());
    if (authored?.statement) clock = authored.clock;
  } else if (ownerKind === 'clips') {
    try {
      const bpm = getClipPlaybackTempo(data);
      if (bpm !== 60) {
        clock = new TempoMap();
        clock.setTempo(bpm);
        clock.setEnabled(true);
      }
    } catch {
      // The launcher reports unsupported clocks. Those projects remain editable.
    }
  }
  if (!clock) return context;
  const playback = new TimeContext(context);
  playback.setTempoMap(clock);
  return playback;
}
