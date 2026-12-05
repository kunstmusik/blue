import type { BlueData } from '../blue-data';
import type { CompileData } from '../compile-data';
import { AudioClip } from '../score/audio/audio-clip';
import { AudioLayoutCompileError } from '../score/audio/audio-layout';
import {
  getAudioClipScoreInterval,
  getConstantTempo,
  type AudioClipScoreInterval,
} from '../score/audio/audio-clip-timing';
import { TrackLayerGroup } from '../score/track/track-layer-group';
import type { TempoMap } from '../time/tempo-map';
import {
  getScoreTempoLines,
  readAudioClipScoreTempo,
  rebaseAudioClipTempoStatement,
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
        if (!(item instanceof AudioClip) || !item.getExcerpt()) continue;
        const interval = getAudioClipScoreInterval(item, context, start, end, clock);
        if (interval) events.push({ clip: item, track, interval });
      }
    }
  }
  return events;
}

/** Returns bounded AudioClips intersecting the selected and audible standard Score render window. */
export function collectAudibleScoreAudioExcerpts(
  data: BlueData,
  isDiskRender = false,
): AudioClip[] {
  const context = data.getScore().getTimeContext();
  const projectClock = context.getTempoMap();
  const clock = projectClock.isEnabled()
    ? projectClock
    : (readAudioClipScoreTempo(data.getGlobalOrcSco().getGlobalSco())?.clock ?? projectClock);
  const { startTime, endTime } = getRenderWindow(data, isDiskRender ? 'disk' : 'realtime');
  return collectAudioExcerpts(data, startTime, endTime, clock).map(({ clip }) => clip);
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
  const authored = readAudioClipScoreTempo(globalScore);
  const clock = projectClock.isEnabled() ? projectClock : (authored?.clock ?? projectClock);
  const events = new Map<AudioClip, ScoreAudioEvent>();
  let syncedClip: AudioClip | undefined;
  for (const { clip, track, interval } of collectAudioExcerpts(data, start, end, clock)) {
    const sync = clip.getExcerpt()?.mode === 'sync';
    let tempo: number | null = null;
    if (sync) {
      syncedClip ??= clip;
      if (!authored || (projectClock.isEnabled() && authored.statement !== undefined))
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
  const ownsClock = !!authored && !(projectClock.isEnabled() && authored.statement !== undefined);
  if (events.size && ownsClock && authored.statement !== undefined)
    globalScore = globalScore
      .split(/\r?\n/)
      .filter((line) => line !== authored.statement)
      .join('\n');
  scoreAudioExcerptPlans.set(compileData, { clock, events, globalScore, syncedClip, ownsClock });
}

export function getBoundedScoreGlobalScore(
  compileData: CompileData,
  arrangementScore: string,
  start: number,
  end: number,
): string | undefined {
  const plan = scoreAudioExcerptPlans.get(compileData);
  if (!plan?.ownsClock || !plan.events.size) return undefined;
  if (getScoreTempoLines(arrangementScore).length || !readAudioClipScoreTempo(arrangementScore)) {
    if (!plan.syncedClip) return undefined;
    throw namedClipCompileError(
      plan.syncedClip,
      'remove competing tempo or score sections from instrument Global Score, or switch to Original speed.',
      'UNSUPPORTED_AUDIO_CLIP_TEMPO',
    );
  }
  return [plan.globalScore, rebaseAudioClipTempoStatement(plan.clock, start, end)]
    .filter(Boolean)
    .join('\n');
}
