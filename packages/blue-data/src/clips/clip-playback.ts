import type { BlueData } from '../blue-data';
import {
  buildRuntimeClipCSDAsync,
  buildRuntimeScoreCSD,
  type RenderCsdResult,
} from '../blue-data/csd-policy';
import type { CompileData } from '../compile-data';
import type { JavaScriptSession } from '../javascript-runtime';
import type { JavaRuntimeClientContract } from '../java-runtime';
import type { ScoreGenerationOptions } from '../score/score-generation-options';
import { createRenderSnapshot, getNchnls } from '../blue-data/csd-parameter-score';
import { getEffectiveTrackLayerMuteSoloMode } from '../blue-data/csd-disk-pruning';
import { NoteProcessorChain } from '../note-processors/note-processor-chain';
import { AudioClip } from '../score/audio/audio-clip';
import { isSyncedAudioClipMode } from '../score/audio/audio-clip-timing';
import {
  copyRuntimeScoreSourceKeys,
  qualifyRuntimeScoreProcessors,
  qualifyRuntimeScoreRollNotes,
  readRuntimeScoreTempo,
  type RuntimeScoreEvent,
  type RuntimeScoreOptions,
  type RuntimeScoreTempoPoint,
} from '../score/runtime-score';
import {
  beginRuntimeClipScore,
  compiledClipTargets,
  MAX_RUNTIME_SCORE_EVENTS,
  MAX_RUNTIME_SCORE_PFIELDS,
  MAX_RUNTIME_SCORE_TOTAL_PFIELDS,
  RUNTIME_SCORE_NUMBER,
  setRuntimeScoreSources,
} from '../score/runtime-score-provenance';
import { Track, type TrackItem } from '../score/track/track';
import {
  prepareClipAudioReaders,
  registerPreparedClipAudio,
} from '../score/track/track-audio-playback';
import { TrackLayerGroup } from '../score/track/track-layer-group';
import { GenericScore } from '../sound-objects/generic-score';
import { Instance } from '../sound-objects/instance';
import type { NoteList } from '../sound-objects/note-list';
import { PianoRoll } from '../sound-objects/piano-roll';
import { TempoMap } from '../time/tempo-map';
import type { TimeContext } from '../time/time-context';
import { cloneTrackItem } from './clip-copy';
import { assertOwnedClip, type SceneCell } from './clips';

/** Identifies one occupied Clips cell in the current project. */
export interface ClipPlaybackSelection {
  /** Persistent scene ID. */
  readonly sceneId: string;
  /** Persistent clip ID. */
  readonly clipId: string;
  /** A playing loop can be edited down to a silent cycle and filled again. */
  readonly allowEmptyCycle?: boolean;
}

/** Finite events for a single immutable launch cycle. */
export interface PreparedPlaybackClip {
  /** Persistent clip ID. */
  readonly clipId: string;
  /** Persistent root Track group's ID. */
  readonly groupId: string;
  /** Persistent owning Track's ID. */
  readonly trackId: string;
  /** Positive cycle length in beats under the playback clock. */
  readonly durationBeats: number;
  /** True when the engine should launch successive complete cycles. */
  readonly loop: boolean;
  /** Present for the generated file reader whose source and fades follow a mid-clip launch. */
  readonly audioReader?: true;
  /** Finite numeric events in clip-local beat coordinates, sorted by onset. */
  readonly events: readonly RuntimeScoreEvent[];
}

/** The detached launcher startup and selected cycles, or a recoverable diagnostic. */
export type ClipPlaybackPreparation =
  | {
      /** The selected cycles and startup project are eligible. */
      readonly eligible: true;
      /** Startup-only CSD and fixed control bindings compiled for the live launcher. */
      readonly startup: RenderCsdResult;
      /** Structural dependencies that must match an existing launcher performance. */
      readonly startupDependencySignature: string;
      /** Numeric definitions emitted by the orchestra compiler, including per-Track file readers. */
      readonly instrumentNumbers: ReadonlySet<number>;
      /** The launcher's constant positive tempo at beat zero. */
      readonly tempo: readonly [RuntimeScoreTempoPoint];
      /** Selected clips in request order. */
      readonly clips: readonly PreparedPlaybackClip[];
    }
  | {
      /** The requested selection or startup project is ineligible. */
      readonly eligible: false;
      /** Actionable launch diagnostic. */
      readonly reason: string;
    };

type OccupiedCell = Extract<SceneCell, { kind: 'clip' }>;

function qualifyClipSource(item: TrackItem, context: TimeContext): PianoRoll | null {
  if (item instanceof AudioClip) {
    if (
      ![item.getFadeIn(), item.getFadeOut()].every((value) => Number.isFinite(value) && value >= 0)
    ) {
      throw new Error('Use finite, nonnegative audio fades.');
    }
    return null;
  }

  let source = item;
  while (source instanceof Instance && Object.getPrototypeOf(source) === Instance.prototype) {
    qualifyRuntimeScoreProcessors(source.getNoteProcessorChain());
    source = source.getSoundObject()!;
  }
  qualifyRuntimeScoreProcessors(source.getNoteProcessorChain());
  if (source instanceof PianoRoll && Object.getPrototypeOf(source) === PianoRoll.prototype) {
    qualifyRuntimeScoreRollNotes([source], context);
    return source;
  }
  if (source instanceof GenericScore && Object.getPrototypeOf(source) === GenericScore.prototype) {
    let count = 0;
    let fieldCount = 0;
    for (const line of source.getScoreText().split(/\r?\n/)) {
      const statement = line.split(/;|\/\//, 1)[0]!.trim();
      if (!statement) continue;
      const fields = statement.slice(1).trim().split(/\s+/);
      if (
        !statement.startsWith('i') ||
        fields.length < 3 ||
        fields.length > MAX_RUNTIME_SCORE_PFIELDS ||
        !fields.every((value) => RUNTIME_SCORE_NUMBER.test(value) && Number.isFinite(Number(value)))
      ) {
        throw new Error('Use explicit numeric i-statements in a GenericScore clip.');
      }
      fieldCount += fields.length;
      if (++count > MAX_RUNTIME_SCORE_EVENTS || fieldCount > MAX_RUNTIME_SCORE_TOTAL_PFIELDS) {
        throw new Error('Reduce the number of events or p-fields in this clip.');
      }
    }
    return null;
  }
  throw new Error(
    'Use a PianoRoll, a numeric GenericScore, a compatible library Instance, or a file-backed AudioClip.',
  );
}

function prepareLocalEvents(
  cell: OccupiedCell,
  notes: NoteList,
  durationBeats: number,
  trackTarget: number | undefined,
  arrangementTargets: ReadonlySet<number>,
  allowEmptyCycle: boolean,
): RuntimeScoreEvent[] {
  if (!notes.length && !allowEmptyCycle)
    throw new Error('Add at least one playable event to this clip.');
  if (notes.length > MAX_RUNTIME_SCORE_EVENTS)
    throw new Error('Reduce the number of events in this clip.');
  const events: RuntimeScoreEvent[] = [];
  for (const note of notes) {
    const startBeat = note.getStartTime();
    const duration = note.getSubjectiveDuration();
    const end = startBeat + duration;
    const endBeat = Math.min(end, durationBeats);
    if (
      note.isTiedNote() ||
      !Number.isFinite(end) ||
      startBeat < 0 ||
      !(endBeat > startBeat) ||
      end - durationBeats > Number.EPSILON * Math.max(end, durationBeats) * 8
    ) {
      throw new Error(
        'Use finite untied notes that end within the clip, or increase the clip duration.',
      );
    }

    const pfields = Array.from({ length: note.getPCount() }, (_, index) => {
      const value = note.getPField(index + 1);
      return value !== undefined && RUNTIME_SCORE_NUMBER.test(value) ? Number(value) : NaN;
    });
    pfields[1] = startBeat;
    pfields[2] = endBeat < end ? endBeat - startBeat : duration;
    if (pfields.length > MAX_RUNTIME_SCORE_PFIELDS || !pfields.every(Number.isFinite)) {
      throw new Error('Use finite numeric p-fields within the engine event limit.');
    }
    if (!(cell.item instanceof AudioClip)) {
      const target = pfields[0]!;
      const number = Math.trunc(target);
      if (
        !(note.getTrackInstrumentTarget() === 'assignable' && number === trackTarget) &&
        !arrangementTargets.has(number)
      ) {
        throw new Error(
          `Assign an instrument to the Track or choose an enabled Arrangement instrument for p1 (currently ${target}).`,
        );
      }
    }
    events.push({ key: JSON.stringify([cell.id, events.length]), startBeat, endBeat, pfields });
  }
  return events.sort((a, b) => a.startBeat - b.startBeat);
}

interface CompiledClips {
  startup: RenderCsdResult;
  startupDependencySignature: string;
}

/** Fixed clock and output layout used by native Clips playback. */
export interface ClipPlaybackProfile {
  /** Quarter-note beats per minute. */
  readonly bpm: number;
  /** Audio sample frames per second. */
  readonly sampleRate: number;
}

/**
 * Resolves the constant tempo of Clips playback in quarter-note beats per minute.
 * @throws If the project cannot provide a single effective playback tempo.
 */
export function getClipPlaybackTempo(data: BlueData): number {
  const tempo = readRuntimeScoreTempo(data, true);
  const bpm = tempo[0]!.bpm;
  const secondsPerBeat = 60 / bpm;
  if (tempo.some((point) => point.bpm !== bpm)) {
    throw new Error('Use a constant project tempo for Clips playback.');
  }
  if (!Number.isFinite(secondsPerBeat)) {
    throw new Error('Use a project tempo with a finite beat duration for Clips playback.');
  }
  return bpm;
}

/**
 * Resolves the fixed realtime clock and output rate for a native Clips performance.
 * @throws If the project tempo or realtime audio layout cannot support Clips.
 */
export function getClipPlaybackProfile(data: BlueData): ClipPlaybackProfile {
  const properties = data.getProjectProperties();
  if (
    getNchnls(data) !== 2 ||
    (properties.useZeroDbFS &&
      !(Number(properties.zeroDbFS) > 0 && Number.isFinite(Number(properties.zeroDbFS)))) ||
    ![44100, 48000].includes(Number(properties.sampleRate)) ||
    Number(properties.ksmps) !== 64
  ) {
    throw new Error(
      'Use stereo realtime output at 44,100 or 48,000 Hz with positive 0dBFS and ksmps 64 for Clips playback.',
    );
  }
  return { bpm: getClipPlaybackTempo(data), sampleRate: Number(properties.sampleRate) };
}

/** Reports whether launching this AudioClip requires host-prepared dry audio. */
export function needsPreparedClipAudio(clip: AudioClip): boolean {
  return isSyncedAudioClipMode(clip.getExcerpt()?.mode) || clip.hasNonDefaultProcessing();
}

/** Disposable audio prepared by the host for selected synced Clips. */
export interface ClipPlaybackOptions extends RuntimeScoreOptions {
  /** Verified private playback filenames, keyed by occupied bin ID. */
  readonly preparedAudioByClipId?: ReadonlyMap<string, string>;
}

function clipPlan(
  data: BlueData,
  clips: readonly ClipPlaybackSelection[],
  options: ClipPlaybackOptions,
) {
  const { bpm } = getClipPlaybackProfile(data);
  const secondsPerBeat = 60 / bpm;
  const sources = data.getScore();
  const snapshot = data.deepCopyWithoutScoreLayers('history');
  snapshot.setRenderStartTime(0);
  snapshot.setRenderEndTime(-1);
  const score = snapshot.getScore();
  const context = score.getTimeContext();
  context.setSampleRate(sources.getTimeContext().getSampleRate());
  const clock = new TempoMap();
  clock.setTempo(bpm);
  clock.setEnabled(true);
  context.setTempoMap(clock);
  qualifyRuntimeScoreProcessors(score.getNoteProcessorChain());
  score.splice(0);

  const tracks = new Map<string, { groupId: string; track: Track }>();
  for (const group of sources) {
    if (!(group instanceof TrackLayerGroup)) continue;
    const groupCopy = new TrackLayerGroup();
    groupCopy.setUniqueId(group.getUniqueId());
    score.push(groupCopy);
    for (const source of group) {
      const id = source.getUniqueId();
      if (tracks.has(id)) throw new Error('Clips playback requires unique Track IDs.');
      const track = new Track();
      track.setUniqueId(id);
      track.setName(source.getName());
      track.setNoteProcessorChain(new NoteProcessorChain(source.getNoteProcessorChain()));
      track.setInstrument(source.getInstrument());
      tracks.set(id, { groupId: group.getUniqueId(), track });
      groupCopy.push(track);
    }
  }

  const prepared: PreparedPlaybackClip[] = [];
  const copiedLibrary = snapshot.getSoundObjectLibrary().getAllObjects();
  const libraryCopies = new Map(
    data
      .getSoundObjectLibrary()
      .getAllObjects()
      .map((item, index) => [item, copiedLibrary[index]!]),
  );
  const selected = new Set<string>();
  let totalEvents = 0;
  let totalFields = 0;
  let arrangementTargets: ReadonlySet<number> = new Set();
  let emittedTargets: ReadonlySet<number> | undefined;
  const configure = (compileData: CompileData) => {
    // The catalog precedes the generated audio readers and always-on instruments.
    arrangementTargets = new Set(
      compileData
        .getCompiledMidiInstrumentTargets()
        .flatMap((target) =>
          target.kind === 'orchestra'
            ? String(target.runtimeInstrumentId).split(',').map(Number).filter(Number.isSafeInteger)
            : [],
        ),
    );
    emittedTargets = compiledClipTargets.get(compileData);

    setRuntimeScoreSources(compileData, new Map());
    prepareClipAudioReaders(compileData, tracks.keys(), context, secondsPerBeat);
  };
  const generate = (compileData: CompileData, scoreOptions: ScoreGenerationOptions) => {
    const prepareEvents = (cell: OccupiedCell, allowEmptyCycle: boolean) => {
      assertOwnedClip(data, cell);
      const trackInfo = tracks.get(cell.trackId);
      if (!trackInfo || trackInfo.groupId !== cell.groupId)
        throw new Error('Choose an existing Track.');
      const { track } = trackInfo;
      qualifyRuntimeScoreProcessors(track.getNoteProcessorChain());
      const item = cloneTrackItem(cell.item, 'history');
      if (item instanceof Instance) item.setSoundObject(libraryCopies.get(item.getSoundObject()!)!);
      if (
        item instanceof AudioClip &&
        (track.getNoteProcessorChain().getProcessors().length ||
          score.getNoteProcessorChain().getProcessors().length)
      ) {
        throw new Error(
          'Remove the Track and Score note processors before launching an AudioClip.',
        );
      }
      const roll = qualifyClipSource(item, context);
      const durationBeats =
        item instanceof AudioClip
          ? item.getTimelineDurationBeats(context)
          : item.getSubjectiveDuration().toBeats(context);
      if (item instanceof AudioClip && needsPreparedClipAudio(item)) {
        const prepared = options.preparedAudioByClipId?.get(cell.id);
        if (!prepared)
          throw new Error('Prepare the synced original recording before launching this clip.');
        registerPreparedClipAudio(compileData, item, prepared);
      }
      if (!Number.isFinite(durationBeats) || durationBeats <= 0)
        throw new Error('Set a finite positive clip duration.');
      if (
        item instanceof AudioClip &&
        item.getFadeIn() + item.getFadeOut() > durationBeats * secondsPerBeat
      ) {
        throw new Error('Shorten the audio fades to fit within the clip duration.');
      }
      let sourceId = 0;
      setRuntimeScoreSources(
        compileData,
        roll ? copyRuntimeScoreSourceKeys([roll], [roll], () => String(sourceId++)) : new Map(),
      );
      beginRuntimeClipScore(compileData);
      track.push(item);
      try {
        const notes = score.generateForCSD(compileData, 0, -1, scoreOptions);
        const trackTarget = compileData.getTrackInstrumentId(cell.trackId);
        const events = prepareLocalEvents(
          cell,
          notes,
          durationBeats,
          trackTarget === undefined ? undefined : Number(trackTarget),
          arrangementTargets,
          allowEmptyCycle,
        );
        totalEvents += events.length;
        for (const event of events) totalFields += event.pfields.length;
        if (
          totalEvents > MAX_RUNTIME_SCORE_EVENTS ||
          totalFields > MAX_RUNTIME_SCORE_TOTAL_PFIELDS
        ) {
          throw new Error('Launch fewer clips or reduce the number of events and p-fields.');
        }
        prepared.push({
          clipId: cell.id,
          groupId: cell.groupId,
          trackId: cell.trackId,
          durationBeats,
          loop: cell.mode === 'loop',
          ...(item instanceof AudioClip && { audioReader: true as const }),
          events,
        });
      } finally {
        track.clearScoreObjects();
      }
    };

    for (const { sceneId, clipId, allowEmptyCycle = false } of clips) {
      const scene = data.getClips().getScene(sceneId);
      const cell = scene?.cells.find(
        (entry): entry is OccupiedCell => entry.kind === 'clip' && entry.id === clipId,
      );
      if (!cell) throw new Error('The requested clip no longer exists in its scene.');
      if (selected.has(clipId)) throw new Error('Choose each clip once per launch.');
      selected.add(clipId);
      try {
        prepareEvents(cell, allowEmptyCycle);
      } catch (error) {
        const message = error instanceof Error ? error.message : String(error);
        throw new Error(
          `Clips playback could not prepare "${cell.item.getName()}" in "${scene!.name}". ${message}`,
        );
      }
    }
  };
  const finish = (
    compiled: CompiledClips,
    cachedTargets?: ReadonlySet<number>,
  ): ClipPlaybackPreparation => {
    const instrumentNumbers = cachedTargets ?? emittedTargets!;
    for (const clip of prepared) {
      for (const event of clip.events) {
        if (!instrumentNumbers.has(Math.trunc(event.pfields[0]!))) {
          throw new Error(`Instrument ${event.pfields[0]} did not generate a playable definition.`);
        }
      }
    }
    return {
      eligible: true,
      startup: compiled.startup,
      startupDependencySignature: cachedTargets
        ? compiled.startupDependencySignature
        : `Clips tempo ${bpm}\n${compiled.startupDependencySignature}`,
      instrumentNumbers,
      tempo: [{ beat: 0, bpm, linear: false }],
      clips: prepared,
    };
  };
  return { snapshot, configure, generate, finish };
}

function clipPreparationError(error: unknown): ClipPlaybackPreparation {
  return { eligible: false, reason: error instanceof Error ? error.message : String(error) };
}

/**
 * Prepares finite clip-local events and the compiled Track and Arrangement instruments in a detached project.
 * Uses the Track's normal instrument generator, p-fields, parameters, orchestra dependencies and mixer routing.
 * Use {@link prepareClipPlaybackAsync} for instruments that need a host runtime.
 * @param data - Canonical project containing the clips.
 * @param clips - Occupied cells in launch order. An empty selection prepares the orchestra alone.
 * @param options - Resolved audio layout and optional mixer metering.
 * @returns Startup CSD and cycles, or an actionable preparation error.
 */
export function prepareClipPlayback(
  data: BlueData,
  clips: readonly ClipPlaybackSelection[],
  options: ClipPlaybackOptions = {},
): ClipPlaybackPreparation {
  try {
    const plan = clipPlan(data, clips, options);
    return plan.finish(
      buildRuntimeScoreCSD(
        plan.snapshot,
        plan.configure,
        options.emitMetering,
        options.layoutManifest,
        plan.generate,
      ),
    );
  } catch (error) {
    return clipPreparationError(error);
  }
}

/**
 * Prepares the same clip cycles using the asynchronous realtime orchestra compiler used by Track instruments.
 * @param data - Canonical project containing the clips.
 * @param clips - Occupied cells in launch order.
 * @param options - Resolved audio layout and optional mixer metering.
 * @param session - Project JavaScript session for instrument generators.
 * @param runtimeClient - Host Java runtime for Python instruments.
 * @param compiled - Orchestra prepared with the same startup dependencies, to generate only the requested notes.
 * @returns Startup CSD and cycles, or an actionable preparation error.
 */
export async function prepareClipPlaybackAsync(
  data: BlueData,
  clips: readonly ClipPlaybackSelection[],
  options: ClipPlaybackOptions = {},
  session?: JavaScriptSession,
  runtimeClient?: JavaRuntimeClientContract | null,
  compiled?: Extract<ClipPlaybackPreparation, { eligible: true }>,
): Promise<ClipPlaybackPreparation> {
  try {
    const plan = clipPlan(data, clips, options);
    if (compiled) {
      const { compileData, mixer } = createRenderSnapshot(
        plan.snapshot,
        undefined,
        undefined,
        options.layoutManifest,
      );
      compileData.setNchnls(getNchnls(plan.snapshot));
      compileData.setMixerEnabled(mixer.isEnabled());
      plan.configure(compileData);
      plan.generate(compileData, {
        trackLayerMuteSoloMode: getEffectiveTrackLayerMuteSoloMode(
          plan.snapshot,
          mixer.isEnabled(),
        ),
      });
      return plan.finish(compiled, compiled.instrumentNumbers);
    }
    return plan.finish(
      await buildRuntimeClipCSDAsync(
        plan.snapshot,
        plan.configure,
        options.emitMetering ?? false,
        options.layoutManifest,
        plan.generate,
        session,
        runtimeClient,
      ),
    );
  } catch (error) {
    return clipPreparationError(error);
  }
}
