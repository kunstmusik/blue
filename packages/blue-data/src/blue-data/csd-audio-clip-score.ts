import type { BlueData } from '../blue-data';
import type { CompileData } from '../compile-data';
import { AudioClip } from '../score/audio/audio-clip';
import {
  AudioLayoutCompileError,
  type AudioFileLayoutObservation,
} from '../score/audio/audio-layout';
import {
  getAudioClipStretchBounds,
  type AudioClipStretchBounds,
} from '../score/audio/audio-clip-stretch';
import {
  getAudioClipScoreInterval,
  getConstantTempo,
  isSyncedAudioClipMode,
  type AudioClipScoreInterval,
} from '../score/audio/audio-clip-timing';
import { TrackLayerGroup } from '../score/track/track-layer-group';
import type { TempoMap } from '../time/tempo-map';
import {
  readFinalAudioClipScoreTempo,
  rebaseAudioClipTempoStatement,
  removeAudioClipScoreTempo,
} from '../utilities/csd-render';
import { getEffectiveTrackLayerMuteSoloMode } from './csd-disk-pruning';
import { buildBlueMixerGateContext } from './csd-mixer-codegen';
import { getRenderWindow } from './csd-parameter-score';

interface ScoreAudioEvent {
  readonly interval: AudioClipScoreInterval;
  readonly tempo: number | null;
}

export const scoreAudioExcerptPlans = new WeakMap<
  CompileData,
  {
    clock: TempoMap;
    events: ReadonlyMap<AudioClip, ScoreAudioEvent>;
    globalScore: string;
    sectioned: boolean;
    syncedClip?: AudioClip;
    ownsClock: boolean;
  }
>();

export function namedClipCompileError(
  clip: AudioClip,
  message: string,
  code: string,
): AudioLayoutCompileError {
  const name = clip.getName() || clip.getAudioFile() || 'AudioClip';
  return new AudioLayoutCompileError(`AudioClip "${name}": ${message}`, {
    code,
    filePath: clip.getAudioFile(),
  });
}

/** A Score reader that needs verified media, with the effective playback clock in seconds. */
export interface ScoreAudioClipReaderUse {
  /** Clip whose source facts must be verified. */
  readonly clip: AudioClip;
  /** Full timeline gate duration in output seconds. */
  readonly outputSeconds: number;
  /** Render entry measured in output seconds from the clip's leading edge. */
  readonly entrySeconds: number;
}

/** Reports whether the standard Score reader needs a verified GEN01 source table. */
export function usesScoreAudioClipTable(clip: AudioClip): boolean {
  return (
    isSyncedAudioClipMode(clip.getExcerpt()?.mode) || clip.getPitchRatio() !== 1 || clip.isReverse()
  );
}

/**
 * Resolves the verified source frames used by the Score reader.
 * @param use - The audible timeline gate and render entry for this clip.
 * @param media - Host observations for the original recording.
 * @returns Reader bounds with zero table samples for a streaming excerpt, or null when a
 * non-looping historical clip has already passed the end of its source.
 * @throws RangeError when media or source bounds cannot support playback.
 */
export function getScoreAudioClipSourceBounds(
  { clip, outputSeconds, entrySeconds }: ScoreAudioClipReaderUse,
  media: AudioFileLayoutObservation | undefined,
): AudioClipStretchBounds | null {
  const sampleRate = media?.sampleRate;
  const channels = media?.channels;
  if (
    media?.status !== 'verified' ||
    !sampleRate ||
    (channels !== 1 && channels !== 2) ||
    (media.frameCount === undefined && media.duration === undefined)
  )
    throw new RangeError('Verify or relink the original mono or stereo WAV/AIFF recording.');

  const sourceFrames = media.frameCount ?? Math.round(media.duration! * sampleRate);
  const fileSeconds = sourceFrames / sampleRate;
  const excerpt = clip.getExcerpt();
  const offset = clip.getFileStartTime();
  let sourceInSeconds = offset;
  let sourceOutSeconds = excerpt?.endSeconds ?? fileSeconds;
  if (!excerpt) {
    if (!Number.isFinite(offset) || offset < 0)
      throw new RangeError('Set a finite nonnegative source offset.');
    if (clip.isLooping()) {
      sourceInSeconds = 0;
    } else {
      const passSeconds = Math.min(outputSeconds, fileSeconds - offset);
      if (entrySeconds >= passSeconds) return null;
      if (clip.isReverse()) {
        sourceOutSeconds = fileSeconds - offset;
        sourceInSeconds = Math.max(0, sourceOutSeconds - passSeconds);
      } else {
        sourceOutSeconds = Math.min(fileSeconds, offset + passSeconds);
      }
    }
  }
  if (usesScoreAudioClipTable(clip))
    return getAudioClipStretchBounds({
      sourceInSeconds,
      sourceOutSeconds,
      sourceSampleRate: sampleRate,
      sourceFrames,
      channels,
    });
  const sourceInFrame = Math.round(sourceInSeconds * sampleRate);
  const sourceOutFrame = Math.round(sourceOutSeconds * sampleRate);
  if (
    !Number.isSafeInteger(sourceInFrame) ||
    !Number.isSafeInteger(sourceOutFrame) ||
    sourceInFrame < 0 ||
    sourceInFrame >= sourceOutFrame ||
    sourceOutFrame > sourceFrames
  )
    throw new RangeError('Select an excerpt within the verified recording.');
  return { sourceInFrame, sourceOutFrame, sampleCount: 0 };
}

function collectAudioExcerpts(data: BlueData, start: number, end: number, clock: TempoMap) {
  const score = data.getScore();
  const context = score.getTimeContext();
  const mixer = data.getMixer();
  const gating = getEffectiveTrackLayerMuteSoloMode(data, mixer.isEnabled()) === 'audio';
  const eventSolo = !gating && score.some((group) => group.hasSoloLayers());
  const gates = gating ? buildBlueMixerGateContext(mixer, 'fixed', false) : undefined;
  const trackAudibility = new Map<string, boolean>();
  for (const [ordinal, channel] of gates?.orderedChannels.entries() ?? []) {
    const track = channel.getAssociation();
    if (track && !trackAudibility.has(track)) {
      const gate = gates?.state.channels.find((entry) => entry.ordinal === ordinal);
      trackAudibility.set(track, gate?.reachesAudibleOutput ?? true);
    }
  }
  const masterOrdinal = gates?.channelOrdinals.get(mixer.getMaster());
  const masterAudible =
    gates?.state.channels.find((entry) => entry.ordinal === masterOrdinal)?.reachesAudibleOutput ??
    true;
  const events = [];
  for (const group of score) {
    if (!(group instanceof TrackLayerGroup)) continue;
    for (const track of group) {
      if (
        (!gating && (track.isMuted() || (eventSolo && !track.isSolo()))) ||
        (gating && !(trackAudibility.get(track.getUniqueId()) ?? masterAudible))
      )
        continue;
      for (const item of track) {
        if (!(item instanceof AudioClip)) continue;
        if (!item.getExcerpt() && !usesScoreAudioClipTable(item)) continue;
        const interval = getAudioClipScoreInterval(item, context, start, end, clock);
        if (interval) events.push({ clip: item, track, interval });
      }
    }
  }
  return events;
}

/** Returns AudioClips needing verified media in the selected and audible standard Score window. */
export function collectAudibleScoreAudioExcerpts(
  data: BlueData,
  isDiskRender = false,
): AudioClip[] {
  return collectAudibleScoreAudioReaderUses(data, isDiskRender).map(({ clip }) => clip);
}

/** Collects Score readers requiring verified media, using the same effective clock as code generation. */
export function collectAudibleScoreAudioReaderUses(
  data: BlueData,
  isDiskRender = false,
): ScoreAudioClipReaderUse[] {
  const context = data.getScore().getTimeContext();
  const projectClock = context.getTempoMap();
  const clock = projectClock.isEnabled()
    ? projectClock
    : (readFinalAudioClipScoreTempo(data.getGlobalOrcSco().getGlobalSco()).tempo?.clock ??
      projectClock);
  const { startTime, endTime } = getRenderWindow(data, isDiskRender ? 'disk' : 'realtime');
  return collectAudioExcerpts(data, startTime, endTime, clock).map(({ clip, interval }) => {
    const startSeconds = clock.beatsToSeconds(interval.start);
    return {
      clip,
      outputSeconds: clock.beatsToSeconds(interval.end) - startSeconds,
      entrySeconds: clock.beatsToSeconds(interval.entry) - startSeconds,
    };
  });
}

export function planScoreAudioExcerpts(
  data: BlueData,
  compileData: CompileData,
  globalScore: string,
  start: number,
  end: number,
): void {
  const score = data.getScore();
  const projectClock = score.getTimeContext().getTempoMap();
  const { firstLine, tempo: authored } = readFinalAudioClipScoreTempo(globalScore);
  const sectioned = firstLine > 0;
  const ownsClock = !!authored && !(projectClock.isEnabled() && authored.statement !== undefined);
  const clock = projectClock.isEnabled() ? projectClock : (authored?.clock ?? projectClock);
  const events = new Map<AudioClip, ScoreAudioEvent>();
  let syncedClip: AudioClip | undefined;
  for (const { clip, track, interval } of collectAudioExcerpts(data, start, end, clock)) {
    if (sectioned && !ownsClock)
      throw namedClipCompileError(
        clip,
        'could not determine the tempo of the final Global Score section. Use one literal tempo there or use the project tempo map by itself.',
        'UNSUPPORTED_AUDIO_CLIP_TEMPO',
      );
    const sync = isSyncedAudioClipMode(clip.getExcerpt()?.mode);
    let tempo: number | null = null;
    if (sync) {
      syncedClip ??= clip;
      if (!ownsClock)
        throw namedClipCompileError(
          clip,
          'use one literal effective Score tempo or switch to Original speed.',
          'UNSUPPORTED_AUDIO_CLIP_TEMPO',
        );
      if (
        score.getNoteProcessorChain().getProcessors().length ||
        track.getNoteProcessorChain().getProcessors().length
      )
        throw namedClipCompileError(
          clip,
          'remove the Score or Track note processors or switch to Original speed.',
          'UNSUPPORTED_AUDIO_CLIP_TEMPO',
        );
      tempo = getConstantTempo(clock, interval.entry, interval.exit);
      if (tempo === null)
        throw namedClipCompileError(
          clip,
          'use a constant tempo while this excerpt is audible or switch to Original speed.',
          'UNSUPPORTED_AUDIO_CLIP_TEMPO',
        );
    }
    events.set(clip, { interval, tempo });
  }
  if (events.size && ownsClock && authored.statement !== undefined)
    globalScore = removeAudioClipScoreTempo(globalScore, firstLine);
  scoreAudioExcerptPlans.set(compileData, {
    clock,
    events,
    globalScore,
    syncedClip,
    ownsClock,
    sectioned,
  });
}

export function getBoundedScoreGlobalScore(
  compileData: CompileData,
  arrangementScore: string,
  start: number,
  end: number,
): { globalScore: string; clock: TempoMap } | undefined {
  const plan = scoreAudioExcerptPlans.get(compileData);
  if (!plan?.events.size) return undefined;
  const { firstLine, tempo } = readFinalAudioClipScoreTempo(arrangementScore);
  if (firstLine > 0 || tempo?.statement !== undefined || !tempo) {
    const sectioned = plan.sectioned || firstLine > 0;
    const clip = sectioned ? plan.events.keys().next().value : plan.syncedClip;
    if (!clip) return undefined;
    throw namedClipCompileError(
      clip,
      sectioned
        ? 'move tempo and section controls from instrument Global Score to the project Global Score.'
        : 'remove competing tempo or score sections from instrument Global Score, or switch to Original speed.',
      'UNSUPPORTED_AUDIO_CLIP_TEMPO',
    );
  }
  if (!plan.ownsClock) return undefined;
  return {
    globalScore: [plan.globalScore, rebaseAudioClipTempoStatement(plan.clock, start, end)]
      .filter(Boolean)
      .join('\n'),
    clock: plan.clock,
  };
}
