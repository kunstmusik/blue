import {
  setExternalMachineExecutor,
  type ExternalMachineExecutor,
} from '../sound-objects/external';
import {
  createSharedMachinePlanBuilder,
  type SharedMachinePlan,
} from '../blue-data/shared-machine-plan';
import { Machine } from '../sound-objects/machine';
import { deferSoundInstruments, resolveSoundOccurrence } from '../sound-objects/sound-occurrences';
import {
  initializeJavaScriptRuntime,
  JavaScriptSession,
  disposeJavaScriptCompileState,
} from '../javascript-runtime';
import { CSOUND_MAX_OUTPUT_CHANNELS } from '../project-properties';
import type { BlueData } from '../blue-data';
import {
  buildRuntimeClipCSDAsync,
  configureCompileChannels,
  buildRuntimeScoreCSD,
  type RenderCsdResult,
} from '../blue-data/csd-policy';
import { CompileData } from '../compile-data';
import type { JavaRuntimeClientContract } from '../java-runtime';
import type { ScoreGenerationOptions } from '../score/score-generation-options';
import { replaceTrackInstrumentP1 } from '../score/score-generation-options';
import {
  copyMixerRuntimeIdentities,
  createRenderSnapshot,
  getNchnls,
  readPlaybackLayout,
} from '../blue-data/csd-parameter-score';
import { getEffectiveTrackLayerMuteSoloMode } from '../blue-data/csd-disk-pruning';
import { usesScoreAudioClipTable } from '../blue-data/csd-audio-clip-score';
import { BlueSynthBuilder } from '../instruments/blue-synth-builder';
import { BlueX7 } from '../instruments/blue-x7';
import { GenericInstrument } from '../instruments/generic-instrument';
import type { Instrument } from '../instruments/instrument';
import { JavaScriptInstrument } from '../instruments/javascript-instrument';
import { PythonInstrument } from '../instruments/python-instrument';
import { PythonProcessor } from '../note-processors/python-processor';
import { NoteProcessorChain } from '../note-processors/note-processor-chain';
import { AudioClip } from '../score/audio/audio-clip';
import { getAudioClipStretchBounds } from '../score/audio/audio-clip-stretch';
import {
  audioClipFadesFit,
  getAudioClipPlaybackDurationBeats,
  getAudioClipRenderedEntry,
  isSyncedAudioClipMode,
  type AudioClipRenderedEntry,
} from '../score/audio/audio-clip-timing';
import type { AudioLayoutManifest } from '../score/audio/audio-layout';
import {
  copyRuntimeScoreSourceKeys,
  qualifyRuntimeScoreProcessors,
  qualifyRuntimeScoreRollNotes,
  readRuntimeScoreTempo,
  type RuntimeScoreEvent,
  type SharedScoreEventTarget,
  getPortableSourceId,
  type RuntimeScoreOptions,
  type RuntimeScoreTempoPoint,
} from '../score/runtime-score';
import {
  beginRuntimeClipScore,
  compiledClipTargets,
  getOriginalTrackTarget,
  MAX_RUNTIME_SCORE_EVENTS,
  MAX_RUNTIME_SCORE_PFIELDS,
  MAX_RUNTIME_SCORE_TOTAL_PFIELDS,
  RUNTIME_SCORE_NUMBER,
  setRuntimeScoreSources,
} from '../score/runtime-score-provenance';
import { Track, type TrackItem } from '../score/track/track';
import {
  CLIP_AUDIO_READER_FIXED_FIELDS,
  prepareClipAudioReaders,
  registerPreparedClipAudio,
} from '../score/track/track-audio-playback';
import { TrackLayerGroup } from '../score/track/track-layer-group';
import { retainSharedStartupTracks } from '../score/shared-startup-tracks';
import { FrozenSoundObject } from '../sound-objects/frozen-sound-object';
import { GenericScore } from '../sound-objects/generic-score';
import { Instance } from '../sound-objects/instance';
import type { Note } from '../sound-objects/note';
import type { NoteList } from '../sound-objects/note-list';
import { PianoRoll } from '../sound-objects/piano-roll';
import { PolyObject } from '../sound-objects/poly-object';
import type { SoundObject } from '../sound-objects/sound-object';
import { createConstantPlaybackContext, type TimeContext } from '../time/time-context';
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
  /** Prepared pass in project-rate output frames for shared playback. */
  readonly readerEntry?: AudioClipRenderedEntry;
  /** Finite numeric events in clip-local beat coordinates, sorted by onset. */
  readonly events: readonly PreparedClipEvent[];
  /** Private resources used by this cycle, with clocks measured from launch. */
  readonly privateMachinePlan?: SharedMachinePlan;
}

/** One finite Clip event, with an explicit occurrence destination when it uses a private Machine. */
export interface PreparedClipEvent extends RuntimeScoreEvent {
  /** Omitted for installed ordinary targets. */
  readonly target?: Extract<SharedScoreEventTarget, { kind: 'self' }>;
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
      /** Unavailable Arrangement instrument number, excluding any fractional p1 instance suffix. */
      readonly missingInstrument?: number;
    };

class MissingClipInstrumentError extends Error {
  constructor(readonly target: number) {
    super(
      `Assign an instrument to the Track or choose an enabled Arrangement instrument for p1 (currently ${target}).`,
    );
  }
}

type OccupiedCell = Extract<SceneCell, { kind: 'clip' }>;

const MAX_CLIP_PLAYBACK_PATH_BYTES = 4096;
const POSITIVE_INTEGER_ID = /^[1-9]\d*$/;
const CLIP_FILENAME_ENCODER = new TextEncoder();
const CLIP_FILENAME_DECODER = new TextDecoder();

/** Overall status of a non-executing pre-launch Clips eligibility assessment. */
export type ClipPlaybackEligibilityStatus = 'passed' | 'blocked' | 'outstanding';

/** Scope that owns an eligibility diagnostic reason. */
export type ClipPlaybackEligibilityReasonKind = 'project' | 'track' | 'bin';

/** Structured reason describing a known launch blocker or an outstanding non-executing check. */
export interface ClipPlaybackEligibilityReason {
  /** Whether the issue belongs to the project profile, owning Track, or specific bin. */
  readonly kind: ClipPlaybackEligibilityReasonKind;
  /** Whether this finding blocks launch or requires runtime/host verification on launch. */
  readonly status: 'blocked' | 'outstanding';
  /** Stable machine-readable diagnostic code. */
  readonly code: string;
  /** Human-readable explanation of the check result. */
  readonly message: string;
  /** Actionable remediation when {@link status} is `'blocked'`. */
  readonly remedy?: string;
  /** Stable scene ID when scoped to a scene or bin. */
  readonly sceneId?: string;
  /** Stable root Track group ID when scoped to a Track or bin. */
  readonly groupId?: string;
  /** Stable Track ID when scoped to a Track or bin. */
  readonly trackId?: string;
  /** Stable clip/bin ID when scoped to a bin. */
  readonly clipId?: string;
}

/** Identifies one scene or one occupied bin for non-executing pre-launch assessment. */
export interface ClipPlaybackEligibilityTarget {
  /** Persistent scene ID. */
  readonly sceneId: string;
  /** Persistent clip ID when inspecting one bin; omit to inspect all occupied bins in the scene. */
  readonly clipId?: string;
  /** Permits an empty note cycle when re-assessing a playing loop edited down to silence. */
  readonly allowEmptyCycle?: boolean;
}

/** Host-supplied context for non-executing pre-launch Clips eligibility assessment. */
export interface ClipPlaybackEligibilityOptions {
  /** Verified audio file observations and playback paths already probed by the host. */
  readonly layoutManifest?: AudioLayoutManifest | null;
}

/** Result of a non-executing pre-launch Clips eligibility assessment. */
export interface ClipPlaybackEligibilityResult {
  /** Overall outcome: `'blocked'` takes precedence over `'outstanding'`, otherwise `'passed'`. */
  readonly status: ClipPlaybackEligibilityStatus;
  /** Echoed target scope passed to {@link assessClipPlaybackEligibility}. */
  readonly target: ClipPlaybackEligibilityTarget;
  /** All project, Track, and bin blockers and outstanding checks found for the target. */
  readonly reasons: readonly ClipPlaybackEligibilityReason[];
  /** Runtime-only compile, script, media, and launch-admission checks deferred until Play. */
  readonly deferredChecks: readonly string[];
}

interface ProfileDiagnostic {
  readonly code: string;
  readonly message: string;
  readonly remedy: string;
}

interface ScoreTrackRegistry {
  readonly tracks: Map<string, { groupId: string; track: Track }>;
  readonly tracksByAddress: Map<string, Track>;
  readonly duplicates: Array<{ groupId: string; trackId: string }>;
}

interface ArrangementTargetRegistry {
  readonly enabled: Map<number, Instrument[]>;
  readonly disabled: Set<number>;
}

function trackAddressKey(groupId: string, trackId: string): string {
  return `${groupId}\0${trackId}`;
}

function readClipPlaybackLayout(data: BlueData) {
  const properties = data.getProjectProperties();
  const { channels, ksmps, validChannels, validBlock } = readPlaybackLayout(data);
  const sampleRate = Number(properties.sampleRate);
  const diagnostics: ProfileDiagnostic[] = [];
  if (!validChannels) {
    diagnostics.push({
      code: 'unsupported-output-channels',
      message: `Stock Csound 7 supports 1 to ${CSOUND_MAX_OUTPUT_CHANNELS} output channels.`,
      remedy: `Set realtime Channels to a whole number from 1 to ${CSOUND_MAX_OUTPUT_CHANNELS} in Project Properties.`,
    });
  } else if (channels > 2 && data.getMixer().isEnabled() && data.getMixer().isPanningEnabled()) {
    diagnostics.push({
      code: 'unsupported-panning-layout',
      message: 'Mixer panning requires mono or stereo project output.',
      remedy: 'Disable Mixer panning or set realtime Channels to 1 or 2 in Project Properties.',
    });
  }
  if (!Number.isFinite(sampleRate) || sampleRate <= 0) {
    diagnostics.push({
      code: 'unsupported-sample-rate',
      message: 'Clips playback requires a finite positive realtime sample rate.',
      remedy: 'Set a finite positive realtime Sample Rate in Project Properties.',
    });
  }
  if (!validBlock) {
    diagnostics.push({
      code: 'unsupported-ksmps',
      message: 'Clips playback requires a positive whole Csound control block size.',
      remedy: 'Set realtime ksmps to a valid positive integer in Project Properties.',
    });
  }
  if (
    properties.useZeroDbFS &&
    !(Number(properties.zeroDbFS) > 0 && Number.isFinite(Number(properties.zeroDbFS)))
  ) {
    diagnostics.push({
      code: 'invalid-zero-dbfs',
      message: 'Clips playback requires a finite positive 0dBFS level when enabled.',
      remedy: 'Set a positive finite 0dBFS value or disable 0dBFS in Project Properties.',
    });
  }
  return { sampleRate, ksmps, diagnostics };
}

function collectProjectProfileDiagnostics(data: BlueData): {
  diagnostics: ProfileDiagnostic[];
  bpm?: number;
} {
  const { diagnostics } = readClipPlaybackLayout(data);
  let bpm: number | undefined;
  try {
    bpm = getClipPlaybackTempo(data);
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    diagnostics.push({
      code: message.includes('constant project tempo') ? 'non-constant-tempo' : 'invalid-tempo',
      message,
      remedy: 'Use a single constant positive tempo across the project for Clips playback.',
    });
  }
  return { diagnostics, bpm };
}

function collectScoreTrackRegistry(data: BlueData): ScoreTrackRegistry {
  const tracks = new Map<string, { groupId: string; track: Track }>();
  const tracksByAddress = new Map<string, Track>();
  const duplicates: Array<{ groupId: string; trackId: string }> = [];
  for (const group of data.getScore()) {
    if (!(group instanceof TrackLayerGroup)) continue;
    const groupId = group.getUniqueId();
    for (const track of group) {
      const id = track.getUniqueId();
      if (tracks.has(id)) {
        duplicates.push({ groupId, trackId: id });
      } else {
        tracks.set(id, { groupId, track });
      }
      if (!tracksByAddress.has(trackAddressKey(groupId, id))) {
        tracksByAddress.set(trackAddressKey(groupId, id), track);
      }
    }
  }
  return { tracks, tracksByAddress, duplicates };
}

function collectArrangementTargets(data: BlueData): ArrangementTargetRegistry {
  const enabled = new Map<number, Instrument[]>();
  const disabled = new Set<number>();
  for (const assignment of data.getArrangement().getArrangement()) {
    const isEnabled = assignment.enabled && assignment.instr != null;
    for (const rawLabel of assignment.arrangementId.split(',')) {
      const label = rawLabel.trim();
      if (!POSITIVE_INTEGER_ID.test(label)) continue;
      const numericId = Number(label);
      if (!Number.isSafeInteger(numericId)) continue;
      if (isEnabled) {
        let list = enabled.get(numericId);
        if (!list) {
          list = [];
          enabled.set(numericId, list);
        }
        list.push(assignment.instr);
      } else {
        disabled.add(numericId);
      }
    }
  }
  return { enabled, disabled };
}

function validateClipProcessorChain(chain: NoteProcessorChain): string | null {
  try {
    qualifyRuntimeScoreProcessors(chain);
    return null;
  } catch (error) {
    return error instanceof Error ? error.message : String(error);
  }
}

function inspectSoundObjectReferences(
  data: BlueData,
  root: SoundObject,
):
  | { ok: true; instanceChain: Instance[]; source: SoundObject }
  | {
      ok: false;
      code: 'unresolved-instance-reference' | 'cyclic-instance-reference';
      message: string;
      remedy: string;
    } {
  const library = data.getSoundObjectLibrary();
  const visiting = new Set<SoundObject>();
  const visited = new Set<SoundObject>();
  let failure:
    | {
        code: 'unresolved-instance-reference' | 'cyclic-instance-reference';
        message: string;
        remedy: string;
      }
    | undefined;

  const visit = (object: SoundObject): void => {
    if (failure || visited.has(object)) return;
    if (visiting.has(object)) {
      failure = {
        code: 'cyclic-instance-reference',
        message: 'A clip cannot use a cyclic library or object reference.',
        remedy: 'Break the cyclic reference in the SoundObject library.',
      };
      return;
    }
    visiting.add(object);
    if (object instanceof Instance) {
      const reference = object.getSoundObject();
      if (!reference || !library.containsObject(reference)) {
        failure = {
          code: 'unresolved-instance-reference',
          message: 'A clip Instance must resolve to a definition in this project library.',
          remedy: 'Relink this Instance to an existing SoundObject in the project library.',
        };
        return;
      }
      visit(reference);
    } else if (object instanceof FrozenSoundObject) {
      const nested = object.getFrozenSoundObject();
      if (nested) visit(nested);
    } else if (object instanceof PolyObject) {
      for (const layer of object) {
        for (const child of layer) {
          visit(child);
          if (failure) return;
        }
      }
    }
    visiting.delete(object);
    visited.add(object);
  };

  visit(root);
  if (failure) return { ok: false, ...failure };

  const instanceChain: Instance[] = [];
  let source: SoundObject = root;
  while (source instanceof Instance && Object.getPrototypeOf(source) === Instance.prototype) {
    instanceChain.push(source);
    source = source.getSoundObject()!;
  }
  return { ok: true, instanceChain, source };
}

function validateNumericGenericScoreText(scoreText: string): void {
  let count = 0;
  let fieldCount = 0;
  for (const line of scoreText.split(/\r?\n/)) {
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
}

function validateAudioClipFades(item: AudioClip): void {
  if (
    ![item.getFadeIn(), item.getFadeOut()].every((value) => Number.isFinite(value) && value >= 0)
  ) {
    throw new Error('Use finite, nonnegative audio fades.');
  }
}

function machineClipProcessorChain(machine: Machine): NoteProcessorChain {
  const chain = new NoteProcessorChain();
  if (machine.hasCustomScore()) {
    for (const processor of machine.getNoteProcessorChain().getProcessors()) {
      if (!(processor instanceof PythonProcessor)) chain.addProcessor(processor);
    }
  }
  return chain;
}

function qualifyClipSource(item: TrackItem, context: TimeContext): PianoRoll | null {
  if (item instanceof AudioClip) {
    validateAudioClipFades(item);
    return null;
  }

  let source = item;
  while (source instanceof Instance && Object.getPrototypeOf(source) === Instance.prototype) {
    qualifyRuntimeScoreProcessors(source.getNoteProcessorChain());
    source = source.getSoundObject()!;
  }
  if (source instanceof Machine) {
    qualifyRuntimeScoreProcessors(machineClipProcessorChain(source));
    return null;
  }
  qualifyRuntimeScoreProcessors(source.getNoteProcessorChain());
  if (source instanceof PianoRoll && Object.getPrototypeOf(source) === PianoRoll.prototype) {
    qualifyRuntimeScoreRollNotes([source], context, true);
    return source;
  }
  if (source instanceof GenericScore && Object.getPrototypeOf(source) === GenericScore.prototype) {
    validateNumericGenericScoreText(source.getScoreText());
    return null;
  }
  throw new Error(
    'Use a PianoRoll, a numeric GenericScore, a compatible library Instance, or a file-backed AudioClip.',
  );
}

function validateNoteBoundsAndPFields(
  note: Note,
  durationBeats: number,
  dispatchP1?: string,
):
  | { ok: true; startBeat: number; endBeat: number; pfields: number[] }
  | { ok: false; code: 'note-out-of-bounds' | 'invalid-note-pfields'; message: string } {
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
    return {
      ok: false,
      code: 'note-out-of-bounds',
      message: 'Use finite untied notes that end within the clip, or increase the clip duration.',
    };
  }

  const pfields = Array.from({ length: note.getPCount() }, (_, index) => {
    const value = index === 0 && dispatchP1 !== undefined ? dispatchP1 : note.getPField(index + 1);
    return value !== undefined && RUNTIME_SCORE_NUMBER.test(value) ? Number(value) : NaN;
  });
  pfields[1] = startBeat;
  pfields[2] = endBeat < end ? endBeat - startBeat : duration;
  if (pfields.length > MAX_RUNTIME_SCORE_PFIELDS || !pfields.every(Number.isFinite)) {
    return {
      ok: false,
      code: 'invalid-note-pfields',
      message: 'Use finite numeric p-fields within the engine event limit.',
    };
  }
  return { ok: true, startBeat, endBeat, pfields };
}

function prepareLocalEvents(
  cell: OccupiedCell,
  notes: NoteList,
  durationBeats: number,
  trackTarget: number | undefined,
  arrangementTargets: ReadonlySet<number>,
  allowEmptyCycle: boolean,
  retainTrackTarget: boolean,
  acceptedTrackTarget?: number,
  getPrivateTarget?: (note: Note) => PreparedClipEvent['target'],
): PreparedClipEvent[] {
  if (!notes.length && !allowEmptyCycle)
    throw new Error('Add at least one playable event to this clip.');
  if (notes.length > MAX_RUNTIME_SCORE_EVENTS)
    throw new Error('Reduce the number of events in this clip.');
  const events: PreparedClipEvent[] = [];
  for (const note of notes) {
    const privateTarget = getPrivateTarget?.(note);
    const originalTrackTarget = !privateTarget && retainTrackTarget && getOriginalTrackTarget(note);
    const currentP1 = note.getPField(1);
    const currentId = Math.trunc(Number(currentP1));
    const alternate =
      acceptedTrackTarget !== undefined &&
      originalTrackTarget &&
      originalTrackTarget.assignable &&
      currentId !== trackTarget &&
      !arrangementTargets.has(currentId)
        ? replaceTrackInstrumentP1(currentP1, acceptedTrackTarget)
        : undefined;
    const checked = validateNoteBoundsAndPFields(note, durationBeats, alternate);
    if (!checked.ok) throw new Error(checked.message);
    const { startBeat, endBeat, pfields } = checked;
    if (!(cell.item instanceof AudioClip) && !privateTarget) {
      const target = pfields[0]!;
      const number = Math.trunc(target);
      if (
        !(
          note.getTrackInstrumentTarget() === 'assignable' &&
          (number === trackTarget || number === acceptedTrackTarget)
        ) &&
        !arrangementTargets.has(number)
      ) {
        throw new MissingClipInstrumentError(target);
      }
    }
    events.push({
      key: JSON.stringify([cell.id, events.length]),
      startBeat,
      endBeat,
      pfields,
      ...(originalTrackTarget ? { trackTarget: originalTrackTarget } : {}),
      ...(privateTarget && { target: privateTarget }),
    });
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
  /** Finite positive realtime rate in audio sample frames per second. */
  readonly sampleRate: number;
  /** Realtime Csound control block size in sample frames. */
  readonly ksmps: number;
}

/**
 * Resolves the constant tempo of Clips playback in quarter-note beats per minute.
 * @param data - Canonical project whose global score and tempo map define the clock.
 * @returns Positive finite constant tempo in quarter-note beats per minute.
 * @throws If the project cannot provide a single effective playback tempo.
 */
export function getClipPlaybackTempo(data: BlueData): number {
  const tempo = readRuntimeScoreTempo(data, 'clips');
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
 * Resolves the fixed realtime clock, output rate, and control block size for a native Clips performance.
 * @param data - Canonical project whose realtime properties and tempo are inspected.
 * @returns Effective constant BPM, finite positive sample rate in Hz, and positive block size in frames.
 * @throws If the project tempo or realtime audio layout cannot support Clips.
 */
export function getClipPlaybackProfile(data: BlueData): ClipPlaybackProfile {
  const { sampleRate, ksmps, diagnostics } = readClipPlaybackLayout(data);
  if (diagnostics.length) throw new Error(diagnostics[0]!.message);
  return { bpm: getClipPlaybackTempo(data), sampleRate, ksmps };
}

/**
 * Reports whether Sync, Re-Pitch, reverse, or a non-unity pitch requires host-prepared audio.
 * @param clip - Authored audio clip to inspect.
 * @returns `true` when the clip needs a host-prepared derivative file rather than direct streaming.
 */
export function needsPreparedClipAudio(clip: AudioClip): boolean {
  return usesScoreAudioClipTable(clip);
}

/** Disposable audio prepared by the host for selected Clips that cannot stream in place. */
export interface ClipPlaybackOptions extends RuntimeScoreOptions {
  /** Original Track order when launching against a running shared host. New note-only Tracks reuse the existing graph. */
  readonly startupTrackIds?: readonly string[];
  /** Verified private playback filenames, keyed by occupied bin ID. */
  readonly preparedAudioByClipId?: ReadonlyMap<string, string>;
  /** Include the project-rate frame range for AudioClip readers in the shared orchestra. */
  readonly sharedOrchestra?: boolean;
  /** Prepare private resources only after the host has negotiated grouped Machine admission. */
  readonly privateMachines?: boolean;
  /** Acquires Java only for selected Java-backed sources or required startup instruments. */
  readonly ensureJavaRuntime?: () => Promise<JavaRuntimeClientContract | undefined>;
  /** Checks that the launch or refresh still owns preparation before and after asynchronous work. */
  readonly isCurrent?: () => boolean;
  /** Request-local execution of active EXTERNAL Machine sources in asynchronous preparation. */
  readonly executeExternalMachine?: ExternalMachineExecutor;
  /** Accepted instrument sources keyed by canonical Machine identity. */
  readonly acceptedPrivateMachineInstruments?: ReadonlyMap<string, BlueSynthBuilder>;
}

function classifyInstrumentVerification(
  instrument: Instrument,
): { status: 'passed' } | { status: 'outstanding'; code: string; message: string } {
  const name = instrument.getName() || 'untitled';
  if (instrument instanceof JavaScriptInstrument || instrument instanceof PythonInstrument) {
    return {
      status: 'outstanding',
      code: 'script-instrument-outstanding',
      message: `Instrument "${name}" uses script evaluation that only runs during launch compilation.`,
    };
  }
  if (instrument instanceof GenericInstrument) {
    if (!instrument.getText().trim()) {
      return {
        status: 'outstanding',
        code: 'instrument-definition-unverified',
        message: `Instrument "${name}" has empty orchestra text; launch compilation must verify whether a playable definition is emitted.`,
      };
    }
    return { status: 'passed' };
  }
  if (instrument instanceof BlueSynthBuilder) {
    if (!instrument.getInstrumentText().trim()) {
      return {
        status: 'outstanding',
        code: 'instrument-definition-unverified',
        message: `Instrument "${name}" has empty orchestra text; launch compilation must verify whether a playable definition is emitted.`,
      };
    }
    return { status: 'passed' };
  }
  if (instrument instanceof BlueX7) {
    return { status: 'passed' };
  }
  return {
    status: 'outstanding',
    code: 'custom-instrument-outstanding',
    message: `Instrument "${name}" requires launch-time compilation to verify its emitted definition.`,
  };
}

function assessAudioClipManifest(
  clip: AudioClip,
  manifest: AudioLayoutManifest,
  sceneId: string,
  groupId: string,
  trackId: string,
  clipId: string,
): { reasons: ClipPlaybackEligibilityReason[]; filenameLength?: number } {
  const reasons: ClipPlaybackEligibilityReason[] = [];
  const authoredPath = clip.getAudioFile();
  const media = manifest.observations.get(authoredPath);
  const addBinBlocker = (code: string, message: string, remedy: string) => {
    reasons.push({
      kind: 'bin',
      status: 'blocked',
      code,
      message,
      remedy,
      sceneId,
      groupId,
      trackId,
      clipId,
    });
  };

  if (media?.status === 'unreadable') {
    addBinBlocker(
      'unreadable-audio-file',
      'Blue could not read this recording.',
      'Check file permissions or relink to a readable WAV or AIFF recording.',
    );
    return { reasons };
  }
  if (
    media?.status === 'unsupported' ||
    (media?.status === 'verified' && media.channels !== 1 && media.channels !== 2)
  ) {
    addBinBlocker(
      'unsupported-audio-channels',
      'Clips playback requires a mono or stereo recording.',
      'Replace or convert the audio file to 1 or 2 channels.',
    );
    return { reasons };
  }
  if (!media || media.status !== 'verified') {
    addBinBlocker(
      'missing-audio-file',
      'This clip’s recording could not be found.',
      'Relink the AudioClip to an existing mono or stereo audio file.',
    );
    return { reasons };
  }

  const fileStartTime = clip.getFileStartTime();
  if (
    !Number.isFinite(fileStartTime) ||
    fileStartTime < 0 ||
    (!clip.isLooping() && media.duration !== undefined && fileStartTime >= media.duration)
  ) {
    addBinBlocker(
      'audio-offset-out-of-bounds',
      'The source offset falls outside this recording.',
      'Adjust the AudioClip start offset to lie within the verified recording duration.',
    );
  }

  const excerpt = clip.getExcerpt();
  const needsPrepared = needsPreparedClipAudio(clip);
  if (excerpt || needsPrepared) {
    const sampleRate = media.sampleRate;
    const frameCount =
      media.frameCount ??
      (media.duration !== undefined && sampleRate
        ? Math.round(media.duration * sampleRate)
        : undefined);
    const sourceInSeconds = excerpt ? fileStartTime : 0;
    const sourceOutSeconds =
      excerpt?.endSeconds ?? (frameCount && sampleRate ? frameCount / sampleRate : undefined);
    if (
      !sampleRate ||
      !frameCount ||
      sourceOutSeconds === undefined ||
      !Number.isFinite(sourceOutSeconds) ||
      Math.round(sourceOutSeconds * sampleRate) > frameCount ||
      Math.round(sourceOutSeconds * sampleRate) <= Math.round(sourceInSeconds * sampleRate)
    ) {
      addBinBlocker(
        'audio-excerpt-out-of-bounds',
        'The excerpt bounds could not be verified against this recording.',
        'Trim the excerpt within the verified recording duration or relink the file.',
      );
    } else if (needsPrepared && typeof media.channels === 'number') {
      try {
        getAudioClipStretchBounds({
          sourceInSeconds,
          sourceOutSeconds,
          sourceSampleRate: sampleRate,
          sourceFrames: frameCount,
          channels: media.channels,
        });
      } catch (error) {
        addBinBlocker(
          'audio-preparation-bounds',
          error instanceof Error ? error.message : String(error),
          'Select a shorter excerpt closer to the start of the recording.',
        );
      }
    }
  }

  if (!needsPrepared) {
    const path = manifest.playbackPaths?.get(authoredPath);
    if (!path) {
      addBinBlocker(
        'missing-audio-file',
        'The recording could not be resolved to a playable local file.',
        'Relink the AudioClip to a playable local audio file.',
      );
    } else {
      const windowsBytes = manifest.windowsPlaybackPathBytes?.get(authoredPath);
      const playbackPath = windowsBytes
        ? CLIP_FILENAME_DECODER.decode(Uint8Array.from(windowsBytes))
        : path;
      const bytes = CLIP_FILENAME_ENCODER.encode(playbackPath);
      if (
        bytes.length === 0 ||
        bytes.length > MAX_CLIP_PLAYBACK_PATH_BYTES ||
        playbackPath.includes('\0') ||
        CLIP_FILENAME_DECODER.decode(bytes) !== playbackPath
      ) {
        addBinBlocker(
          'invalid-audio-path',
          'The recording path is invalid or too long for playback.',
          'Move or relink the audio file to a valid UTF-8 path under 4,096 bytes.',
        );
      } else {
        return { reasons, filenameLength: bytes.length };
      }
    }
  }

  return { reasons };
}

function assessAudioClipCell(
  cell: OccupiedCell,
  audio: AudioClip,
  sceneId: string,
  track: Track | undefined,
  score: ReturnType<BlueData['getScore']>,
  context: TimeContext,
  secondsPerBeat: number | undefined,
  options: ClipPlaybackEligibilityOptions,
  addReason: (reason: ClipPlaybackEligibilityReason) => void,
  deferredChecks: Set<string>,
): number {
  if (!audio.getAudioFile().trim()) {
    addReason({
      kind: 'bin',
      status: 'blocked',
      code: 'blank-audio-file',
      message: 'An audio clip needs a nonblank file path.',
      remedy: 'Choose or relink a WAV or AIFF file for this AudioClip.',
      sceneId,
      groupId: cell.groupId,
      trackId: cell.trackId,
      clipId: cell.id,
    });
  }
  if (
    (track && track.getNoteProcessorChain().getProcessors().length > 0) ||
    score.getNoteProcessorChain().getProcessors().length > 0
  ) {
    addReason({
      kind: 'bin',
      status: 'blocked',
      code: 'audio-clip-processors-disallowed',
      message: 'Remove the Track and Score note processors before launching an AudioClip.',
      remedy: 'Clear note processors on the owning Track and Score for AudioClip playback.',
      sceneId,
      groupId: cell.groupId,
      trackId: cell.trackId,
      clipId: cell.id,
    });
  }
  const validFades = [audio.getFadeIn(), audio.getFadeOut()].every(
    (value) => Number.isFinite(value) && value >= 0,
  );
  if (!validFades) {
    addReason({
      kind: 'bin',
      status: 'blocked',
      code: 'invalid-audio-fades',
      message: 'Use finite, nonnegative audio fades.',
      remedy: 'Set finite nonnegative fade-in and fade-out durations.',
      sceneId,
      groupId: cell.groupId,
      trackId: cell.trackId,
      clipId: cell.id,
    });
  }
  const durationBeats =
    secondsPerBeat === undefined
      ? audio.getTimelineDurationBeats(context)
      : getAudioClipPlaybackDurationBeats(audio, context, secondsPerBeat);
  if (!Number.isFinite(durationBeats) || durationBeats <= 0) {
    addReason({
      kind: 'bin',
      status: 'blocked',
      code: 'invalid-clip-duration',
      message: 'Set a finite positive clip duration.',
      remedy: 'Set a positive duration or valid excerpt for this AudioClip.',
      sceneId,
      groupId: cell.groupId,
      trackId: cell.trackId,
      clipId: cell.id,
    });
  } else if (
    validFades &&
    secondsPerBeat !== undefined &&
    !audioClipFadesFit(audio.getFadeIn(), audio.getFadeOut(), durationBeats * secondsPerBeat)
  ) {
    addReason({
      kind: 'bin',
      status: 'blocked',
      code: 'audio-fades-exceed-duration',
      message: 'Shorten the audio fades to fit within the clip duration.',
      remedy: 'Reduce fade-in or fade-out so their sum fits within the clip duration.',
      sceneId,
      groupId: cell.groupId,
      trackId: cell.trackId,
      clipId: cell.id,
    });
  }

  const fileStartTime = audio.getFileStartTime();
  if (!Number.isFinite(fileStartTime) || fileStartTime < 0) {
    addReason({
      kind: 'bin',
      status: 'blocked',
      code: 'invalid-audio-offset',
      message: 'Set a finite nonnegative audio file offset.',
      remedy: 'Set a nonnegative source offset in seconds.',
      sceneId,
      groupId: cell.groupId,
      trackId: cell.trackId,
      clipId: cell.id,
    });
  }
  const excerpt = audio.getExcerpt();
  if (
    excerpt &&
    (!Number.isFinite(excerpt.endSeconds) ||
      excerpt.endSeconds <= fileStartTime ||
      (isSyncedAudioClipMode(excerpt.mode) &&
        !(
          typeof excerpt.sourceBpm === 'number' &&
          Number.isFinite(excerpt.sourceBpm) &&
          excerpt.sourceBpm > 0
        )))
  ) {
    addReason({
      kind: 'bin',
      status: 'blocked',
      code: 'invalid-audio-excerpt',
      message: 'AudioClip excerpt bounds or source BPM are invalid.',
      remedy: 'Set valid excerpt bounds and a positive source BPM.',
      sceneId,
      groupId: cell.groupId,
      trackId: cell.trackId,
      clipId: cell.id,
    });
  }
  if (needsPreparedClipAudio(audio)) {
    deferredChecks.add('Time-stretched or reversed audio derivative rendering runs at launch.');
    deferredChecks.add('Prepared audio reader filename p-fields are counted at launch.');
  }

  if (!audio.getAudioFile().trim()) return 0;
  // Even an unresolved playback filename requires at least one encoded byte.
  const minimumFields = CLIP_AUDIO_READER_FIXED_FIELDS + 1;
  if (options.layoutManifest == null) {
    deferredChecks.add(
      'Host audio file existence, channel layout, and excerpt bounds are verified by the host or at launch.',
    );
    addReason({
      kind: 'bin',
      status: 'outstanding',
      code: 'media-observation-outstanding',
      message: 'This recording requires host media verification before launch.',
      sceneId,
      groupId: cell.groupId,
      trackId: cell.trackId,
      clipId: cell.id,
    });
    return minimumFields;
  }
  const { reasons, filenameLength } = assessAudioClipManifest(
    audio,
    options.layoutManifest,
    sceneId,
    cell.groupId,
    cell.trackId,
    cell.id,
  );
  for (const reason of reasons) addReason(reason);
  return filenameLength === undefined
    ? minimumFields
    : CLIP_AUDIO_READER_FIXED_FIELDS + filenameLength;
}

function assessSoundObjectCell(
  data: BlueData,
  cell: OccupiedCell,
  item: SoundObject,
  sceneId: string,
  track: Track | undefined,
  score: ReturnType<BlueData['getScore']>,
  context: TimeContext,
  trackProcessorsValid: boolean,
  scoreProcessorsValid: boolean,
  arrangementTargets: ArrangementTargetRegistry,
  allowEmptyCycle: boolean,
  addReason: (reason: ClipPlaybackEligibilityReason) => void,
  deferredChecks: Set<string>,
): { events: number; fields: number } {
  const durationBeats = item.getSubjectiveDuration().toBeats(context);
  if (!Number.isFinite(durationBeats) || durationBeats <= 0) {
    addReason({
      kind: 'bin',
      status: 'blocked',
      code: 'invalid-clip-duration',
      message: 'Set a finite positive clip duration.',
      remedy: 'Set a positive subjective duration on the clip.',
      sceneId,
      groupId: cell.groupId,
      trackId: cell.trackId,
      clipId: cell.id,
    });
  }

  const refResult = inspectSoundObjectReferences(data, item);
  if (!refResult.ok) {
    addReason({
      kind: 'bin',
      status: 'blocked',
      code: refResult.code,
      message: refResult.message,
      remedy: refResult.remedy,
      sceneId,
      groupId: cell.groupId,
      trackId: cell.trackId,
      clipId: cell.id,
    });
    return { events: 0, fields: 0 };
  }

  let instanceProcessorsValid = true;
  for (const instance of refResult.instanceChain) {
    const instProcErr = validateClipProcessorChain(instance.getNoteProcessorChain());
    if (instProcErr !== null) {
      instanceProcessorsValid = false;
      addReason({
        kind: 'bin',
        status: 'blocked',
        code: 'unsupported-instance-processors',
        message: instProcErr,
        remedy: 'Use only finite Add or Multiply note processors on p4 or p5 on the Instance.',
        sceneId,
        groupId: cell.groupId,
        trackId: cell.trackId,
        clipId: cell.id,
      });
      break;
    }
  }

  const source = refResult.source;
  const sourceProcErr = validateClipProcessorChain(
    source instanceof Machine ? machineClipProcessorChain(source) : source.getNoteProcessorChain(),
  );
  const sourceProcessorsValid = sourceProcErr === null;
  if (!sourceProcessorsValid) {
    addReason({
      kind: 'bin',
      status: 'blocked',
      code: 'unsupported-source-processors',
      message: sourceProcErr,
      remedy: 'Use only finite Add or Multiply note processors on p4 or p5 on the clip source.',
      sceneId,
      groupId: cell.groupId,
      trackId: cell.trackId,
      clipId: cell.id,
    });
  }

  const isPianoRoll =
    source instanceof PianoRoll && Object.getPrototypeOf(source) === PianoRoll.prototype;
  const isGenericScore =
    source instanceof GenericScore && Object.getPrototypeOf(source) === GenericScore.prototype;

  if (source instanceof Machine) {
    if (
      !instanceProcessorsValid ||
      !sourceProcessorsValid ||
      !trackProcessorsValid ||
      !scoreProcessorsValid ||
      !Number.isFinite(durationBeats) ||
      durationBeats <= 0
    )
      return { events: 0, fields: 0 };
    deferredChecks.add('Machine score generation and private instrument bindings');
    addReason({
      kind: 'bin',
      status: 'outstanding',
      code: 'machine-launch-preparation',
      message: 'Machine events and instrument bindings are checked when preparing the launch.',
      sceneId,
      groupId: cell.groupId,
      trackId: cell.trackId,
      clipId: cell.id,
    });
    return { events: 0, fields: 0 };
  }

  if (!isPianoRoll && !isGenericScore) {
    addReason({
      kind: 'bin',
      status: 'blocked',
      code: 'unsupported-sound-object',
      message:
        'Use a PianoRoll, a numeric GenericScore, a compatible library Instance, or a file-backed AudioClip.',
      remedy:
        'Convert or replace this clip with a PianoRoll, numeric GenericScore, compatible Instance, or AudioClip.',
      sceneId,
      groupId: cell.groupId,
      trackId: cell.trackId,
      clipId: cell.id,
    });
    return { events: 0, fields: 0 };
  }

  let sourceQualifies = true;
  if (source instanceof PianoRoll && Object.getPrototypeOf(source) === PianoRoll.prototype) {
    try {
      qualifyRuntimeScoreRollNotes([source], context, true);
    } catch (error) {
      sourceQualifies = false;
      const message = error instanceof Error ? error.message : String(error);
      addReason({
        kind: 'bin',
        status: 'blocked',
        code: message.includes('capacity')
          ? 'clip-event-limit-exceeded'
          : 'invalid-piano-roll-template',
        message,
        remedy: message.includes('capacity')
          ? 'Reduce the number of notes or increase the repeat point.'
          : 'Use a positive numeric PianoRoll instrument such as 1 or 1.125 and valid note templates.',
        sceneId,
        groupId: cell.groupId,
        trackId: cell.trackId,
        clipId: cell.id,
      });
    }
  } else if (
    source instanceof GenericScore &&
    Object.getPrototypeOf(source) === GenericScore.prototype
  ) {
    try {
      validateNumericGenericScoreText(source.getScoreText());
    } catch (error) {
      sourceQualifies = false;
      const message = error instanceof Error ? error.message : String(error);
      addReason({
        kind: 'bin',
        status: 'blocked',
        code: message.includes('Reduce the number of events')
          ? 'clip-event-limit-exceeded'
          : 'malformed-numeric-score',
        message,
        remedy: message.includes('Reduce the number of events')
          ? 'Reduce the number of events or p-fields in this GenericScore.'
          : 'Use explicit numeric i-statements with at least 3 numeric p-fields per line.',
        sceneId,
        groupId: cell.groupId,
        trackId: cell.trackId,
        clipId: cell.id,
      });
    }
  }

  if (
    !sourceQualifies ||
    !instanceProcessorsValid ||
    !sourceProcessorsValid ||
    !trackProcessorsValid ||
    !scoreProcessorsValid ||
    !Number.isFinite(durationBeats) ||
    durationBeats <= 0
  ) {
    return { events: 0, fields: 0 };
  }

  // Generate pure numeric events without touching scripts, orchestra compilation, or project state.
  let generatedNotes: NoteList;
  try {
    const emptyCompileData = CompileData.createEmptyCompileData();
    let sourceId = 0;
    setRuntimeScoreSources(
      emptyCompileData,
      source instanceof PianoRoll && Object.getPrototypeOf(source) === PianoRoll.prototype
        ? copyRuntimeScoreSourceKeys([source], [source], () => String(sourceId++))
        : new Map(),
    );
    beginRuntimeClipScore(emptyCompileData);
    generatedNotes = item.generateForCSD(context, emptyCompileData, 0, -1);
    if (track) generatedNotes = track.getNoteProcessorChain().apply(generatedNotes);
    generatedNotes = score.getNoteProcessorChain().apply(generatedNotes);
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    addReason({
      kind: 'bin',
      status: 'blocked',
      code: message.includes('capacity') ? 'clip-event-limit-exceeded' : 'note-generation-failed',
      message,
      remedy: 'Check the clip duration, repeat point, and note processor p-field values.',
      sceneId,
      groupId: cell.groupId,
      trackId: cell.trackId,
      clipId: cell.id,
    });
    return { events: 0, fields: 0 };
  }

  if (!generatedNotes.length && !allowEmptyCycle) {
    addReason({
      kind: 'bin',
      status: 'blocked',
      code: 'empty-clip-cycle',
      message: 'Add at least one playable event to this clip.',
      remedy: 'Add at least one note inside the clip duration.',
      sceneId,
      groupId: cell.groupId,
      trackId: cell.trackId,
      clipId: cell.id,
    });
    return { events: 0, fields: 0 };
  }
  if (generatedNotes.length > MAX_RUNTIME_SCORE_EVENTS) {
    addReason({
      kind: 'bin',
      status: 'blocked',
      code: 'clip-event-limit-exceeded',
      message: 'Reduce the number of events in this clip.',
      remedy: 'Keep generated clip events within the 8,192-event limit.',
      sceneId,
      groupId: cell.groupId,
      trackId: cell.trackId,
      clipId: cell.id,
    });
    return { events: 0, fields: 0 };
  }

  const trackInstrument = track?.getInstrument() ?? null;
  const hasEnabledTrackInstrument = Boolean(trackInstrument && trackInstrument.isEnabled());
  const usedArrangementTargets = new Set<number>();
  let usedTrackOverride = false;
  let events = 0;
  let fields = 0;

  for (const note of generatedNotes) {
    const checked = validateNoteBoundsAndPFields(note, durationBeats);
    if (!checked.ok) {
      addReason({
        kind: 'bin',
        status: 'blocked',
        code: checked.code,
        message: checked.message,
        remedy:
          checked.code === 'note-out-of-bounds'
            ? 'Adjust note timings or increase the clip duration so every note fits inside.'
            : 'Ensure all note p-fields are finite numbers within the p-field limit.',
        sceneId,
        groupId: cell.groupId,
        trackId: cell.trackId,
        clipId: cell.id,
      });
      continue;
    }

    events += 1;
    fields += checked.pfields.length;

    const authoredP1 = checked.pfields[0]!;
    const rawNumber = Math.trunc(authoredP1);
    const sentinel = rawNumber === 1 ? 2 : 1;
    const overriddenP1 = hasEnabledTrackInstrument
      ? Number(replaceTrackInstrumentP1(note.getPField(1), sentinel))
      : authoredP1;
    const overriddenNumber = Math.trunc(overriddenP1);

    if (hasEnabledTrackInstrument && overriddenNumber === sentinel) {
      usedTrackOverride = true;
    } else if (authoredP1 >= 1 && arrangementTargets.enabled.has(rawNumber)) {
      usedArrangementTargets.add(rawNumber);
    } else if (authoredP1 >= 1 && arrangementTargets.disabled.has(rawNumber)) {
      addReason({
        kind: 'bin',
        status: 'blocked',
        code: 'disabled-instrument-target',
        message: `Arrangement instrument ${rawNumber} is disabled for p1 (currently ${authoredP1}).`,
        remedy: `Enable Arrangement instrument ${rawNumber} or assign an enabled instrument to the Track.`,
        sceneId,
        groupId: cell.groupId,
        trackId: cell.trackId,
        clipId: cell.id,
      });
    } else {
      addReason({
        kind: 'bin',
        status: 'blocked',
        code: 'missing-instrument-target',
        message: `Assign an instrument to the Track or choose an enabled Arrangement instrument for p1 (currently ${authoredP1}).`,
        remedy:
          'Assign an enabled instrument to this Track or add an enabled numeric Arrangement instrument matching p1.',
        sceneId,
        groupId: cell.groupId,
        trackId: cell.trackId,
        clipId: cell.id,
      });
    }
  }

  if (usedTrackOverride && trackInstrument) {
    const verification = classifyInstrumentVerification(trackInstrument);
    if (verification.status === 'outstanding') {
      if (verification.code === 'script-instrument-outstanding') {
        deferredChecks.add('Scripted instrument evaluation runs at launch.');
      }
      addReason({
        kind: 'track',
        status: 'outstanding',
        code: verification.code,
        message: verification.message,
        sceneId,
        groupId: cell.groupId,
        trackId: cell.trackId,
        clipId: cell.id,
      });
    }
  }

  for (const targetNumber of usedArrangementTargets) {
    for (const instr of arrangementTargets.enabled.get(targetNumber) ?? []) {
      const verification = classifyInstrumentVerification(instr);
      if (verification.status === 'outstanding') {
        if (verification.code === 'script-instrument-outstanding') {
          deferredChecks.add('Scripted instrument evaluation runs at launch.');
        }
        addReason({
          kind: 'bin',
          status: 'outstanding',
          code: verification.code,
          message: verification.message,
          sceneId,
          groupId: cell.groupId,
          trackId: cell.trackId,
          clipId: cell.id,
        });
      }
    }
  }

  return { events, fields };
}

/**
 * Evaluates pre-launch Clips eligibility for one occupied bin or one scene without executing project scripts or compiling Csound orchestras.
 *
 * Shares the project profile, Track ownership, `NoteProcessorChain`, `Instance` chain, `AudioClip`,
 * `PianoRoll`, `GenericScore`, and Track/Arrangement instrument resolution rules with launch preparation.
 * Counts audio readers toward scene event and p-field limits, using the resolved playback filename when available.
 * Never calls `buildRuntimeScoreCSD`, `buildRuntimeClipCSDAsync`, `Arrangement.generateOrchestraAsync`,
 * or any JS/Python/Clojure runtime.
 *
 * @param data - Canonical project containing the target scene or bin.
 * @param target - Scene or specific bin selection to inspect.
 * @param options - Optional host-observed audio layout manifest.
 * @returns Structured eligibility status (`'passed'`, `'blocked'`, or `'outstanding'`), typed reasons, and deferred launch checks.
 */
export function assessClipPlaybackEligibility(
  data: BlueData,
  target: ClipPlaybackEligibilityTarget,
  options: ClipPlaybackEligibilityOptions = {},
): ClipPlaybackEligibilityResult {
  const reasons: ClipPlaybackEligibilityReason[] = [];
  const deferredChecks = new Set<string>([
    'Csound orchestra, UDO, mixer routing, and opcode compilation run at launch.',
  ]);
  const seenReasonKeys = new Set<string>();
  const addReason = (reason: ClipPlaybackEligibilityReason) => {
    const dedupKey = [
      reason.kind,
      reason.status,
      reason.code,
      reason.sceneId ?? '',
      reason.groupId ?? '',
      reason.trackId ?? '',
      reason.clipId ?? '',
    ].join('\0');
    if (seenReasonKeys.has(dedupKey)) return;
    seenReasonKeys.add(dedupKey);
    reasons.push(reason);
  };

  // 1. Project profile, tempo, Score processors, and unique Track IDs.
  const profile = collectProjectProfileDiagnostics(data);
  for (const diag of profile.diagnostics) {
    addReason({
      kind: 'project',
      status: 'blocked',
      code: diag.code,
      message: diag.message,
      remedy: diag.remedy,
    });
  }

  const score = data.getScore();
  const scoreProcessorError = validateClipProcessorChain(score.getNoteProcessorChain());
  const scoreProcessorsValid = scoreProcessorError === null;
  if (!scoreProcessorsValid) {
    addReason({
      kind: 'project',
      status: 'blocked',
      code: 'unsupported-score-processors',
      message: scoreProcessorError,
      remedy: 'Use only finite Add or Multiply note processors on p4 or p5 in the Score chain.',
    });
  }

  const trackRegistry = collectScoreTrackRegistry(data);
  for (const dup of trackRegistry.duplicates) {
    addReason({
      kind: 'project',
      status: 'blocked',
      code: 'duplicate-track-id',
      message: 'Clips playback requires unique Track IDs.',
      remedy: 'Assign distinct Track IDs across all Track Layer Groups.',
      groupId: dup.groupId,
      trackId: dup.trackId,
    });
  }

  // 2. Resolve target scene and occupied bin(s).
  const scene = data.getClips().getScene(target.sceneId);
  if (!scene) {
    addReason({
      kind: 'bin',
      status: 'blocked',
      code: 'missing-scene',
      message: 'The requested scene no longer exists.',
      remedy: 'Select an existing scene in the Clips grid.',
      sceneId: target.sceneId,
      ...(target.clipId !== undefined ? { clipId: target.clipId } : {}),
    });
  } else {
    const cellsToCheck: OccupiedCell[] = [];
    if (target.clipId !== undefined) {
      const cell = scene.cells.find(
        (entry): entry is OccupiedCell => entry.kind === 'clip' && entry.id === target.clipId,
      );
      if (!cell) {
        addReason({
          kind: 'bin',
          status: 'blocked',
          code: 'missing-clip',
          message: 'The requested clip no longer exists in its scene.',
          remedy: 'Select an occupied clip bin or place a clip in this cell.',
          sceneId: scene.id,
          clipId: target.clipId,
        });
      } else {
        cellsToCheck.push(cell);
      }
    } else {
      for (const entry of scene.cells) {
        if (entry.kind === 'clip') cellsToCheck.push(entry);
      }
    }

    const context =
      profile.bpm !== undefined
        ? createConstantPlaybackContext(score.getTimeContext(), profile.bpm)
        : score.getTimeContext();
    const secondsPerBeat = profile.bpm !== undefined ? 60 / profile.bpm : undefined;
    const arrangementTargets = collectArrangementTargets(data);
    const allowEmptyCycle = target.allowEmptyCycle ?? false;
    let totalSceneEvents = 0;
    let totalSceneFields = 0;

    for (const cell of cellsToCheck) {
      const track = trackRegistry.tracksByAddress.get(trackAddressKey(cell.groupId, cell.trackId));
      if (!track) {
        addReason({
          kind: 'track',
          status: 'blocked',
          code: 'missing-track',
          message: 'Choose an existing Track.',
          remedy: 'Move or reassign this clip to an existing Track in the Score.',
          sceneId: scene.id,
          groupId: cell.groupId,
          trackId: cell.trackId,
          clipId: cell.id,
        });
      }

      const trackProcessorError = track
        ? validateClipProcessorChain(track.getNoteProcessorChain())
        : null;
      const trackProcessorsValid = trackProcessorError === null;
      if (track && !trackProcessorsValid) {
        addReason({
          kind: 'track',
          status: 'blocked',
          code: 'unsupported-track-processors',
          message: trackProcessorError,
          remedy: 'Use only finite Add or Multiply note processors on p4 or p5 in the Track chain.',
          sceneId: scene.id,
          groupId: cell.groupId,
          trackId: cell.trackId,
          clipId: cell.id,
        });
      }

      if (cell.item.getStartTime().toBeats(context) !== 0) {
        addReason({
          kind: 'bin',
          status: 'blocked',
          code: 'nonzero-clip-start',
          message: 'The outer clip start must be zero.',
          remedy: 'Reset the clip start time to beat 0.',
          sceneId: scene.id,
          groupId: cell.groupId,
          trackId: cell.trackId,
          clipId: cell.id,
        });
      }

      if (cell.item instanceof AudioClip) {
        totalSceneEvents += 1;
        totalSceneFields += assessAudioClipCell(
          cell,
          cell.item,
          scene.id,
          track,
          score,
          context,
          secondsPerBeat,
          options,
          addReason,
          deferredChecks,
        );
      } else {
        const counts = assessSoundObjectCell(
          data,
          cell,
          cell.item,
          scene.id,
          track,
          score,
          context,
          trackProcessorsValid,
          scoreProcessorsValid,
          arrangementTargets,
          allowEmptyCycle,
          addReason,
          deferredChecks,
        );
        totalSceneEvents += counts.events;
        totalSceneFields += counts.fields;
      }
    }

    if (
      totalSceneEvents > MAX_RUNTIME_SCORE_EVENTS ||
      totalSceneFields > MAX_RUNTIME_SCORE_TOTAL_PFIELDS
    ) {
      addReason({
        kind: 'project',
        status: 'blocked',
        code: 'scene-event-limit-exceeded',
        message: 'Launch fewer clips or reduce the number of events and p-fields.',
        remedy: 'Reduce the total event or p-field count across the scene.',
        sceneId: scene.id,
      });
    }
  }

  if (target.clipId !== undefined) {
    deferredChecks.add(
      'Final scene-wide event capacity and engine admission are verified on launch.',
    );
  }

  const hasBlocker = reasons.some((reason) => reason.status === 'blocked');
  const hasOutstanding = reasons.some((reason) => reason.status === 'outstanding');
  const status: ClipPlaybackEligibilityStatus = hasBlocker
    ? 'blocked'
    : hasOutstanding
      ? 'outstanding'
      : 'passed';

  return {
    status,
    target,
    reasons,
    deferredChecks: [...deferredChecks],
  };
}

function clipPlan(
  data: BlueData,
  clips: readonly ClipPlaybackSelection[],
  options: ClipPlaybackOptions,
) {
  const { bpm, sampleRate } = getClipPlaybackProfile(data);
  const secondsPerBeat = 60 / bpm;
  const sources = data.getScore();
  const snapshot = data.deepCopyWithoutScoreLayers('history');
  if (options.liveMixer)
    copyMixerRuntimeIdentities(data.getMixer(), snapshot.getMixer(), options.liveMixer);
  if (options.startupTrackIds) retainSharedStartupTracks(data, snapshot, options.startupTrackIds);
  snapshot.setRenderStartTime(0);
  snapshot.setRenderEndTime(-1);
  const score = snapshot.getScore();
  const context = createConstantPlaybackContext(sources.getTimeContext(), bpm);
  score.setTimeContext(context);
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
  const privateNotes = new Map<
    string,
    {
      trackId: string;
      ownerId: string;
      notes: Map<Note, string>;
    }
  >();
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
  const coldLayout = options.liveOrchestra?.coldSources;
  const acceptedColdTargets =
    Array.isArray(coldLayout) && options.sharedOrchestra
      ? coldLayout.filter((id) => options.liveOrchestra?.acceptedColdPublicIds?.has(id))
      : [];
  let arrangementTargets: ReadonlySet<number> = new Set();
  let emittedTargets: ReadonlySet<number> | undefined;
  const configure = (compileData: CompileData) => {
    prepared.length = 0;
    privateNotes.clear();
    selected.clear();
    totalEvents = 0;
    totalFields = 0;
    deferSoundInstruments(compileData);
    setExternalMachineExecutor(compileData, options.executeExternalMachine);
    // The catalog precedes the generated audio readers and always-on instruments.
    arrangementTargets = new Set([
      ...acceptedColdTargets,
      ...compileData.getCompiledMidiInstrumentTargets().flatMap((target) =>
        target.kind === 'orchestra'
          ? String(target.runtimeInstrumentId)
              .split(',')
              .map((segment) => segment.trim())
              .filter((segment) => /^\d+$/.test(segment))
              .map(Number)
              .filter((id) => Number.isSafeInteger(id) && id > 0)
          : [],
      ),
    ]);
    emittedTargets = compiledClipTargets.get(compileData);

    setRuntimeScoreSources(compileData, new Map());
    prepareClipAudioReaders(
      compileData,
      options.startupTrackIds ?? tracks.keys(),
      context,
      secondsPerBeat,
    );
  };
  const prepareEvents = (
    compileData: CompileData,
    cell: OccupiedCell,
    allowEmptyCycle: boolean,
  ) => {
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
      throw new Error('Remove the Track and Score note processors before launching an AudioClip.');
    }
    const references =
      cell.item instanceof AudioClip ? null : inspectSoundObjectReferences(data, cell.item);
    if (references && !references.ok) throw new Error(references.message);
    const sourceMachine =
      references?.ok && references.source instanceof Machine ? references.source : undefined;
    const roll = qualifyClipSource(item, context);
    const durationBeats =
      item instanceof AudioClip
        ? getAudioClipPlaybackDurationBeats(item, context, secondsPerBeat)
        : item.getSubjectiveDuration().toBeats(context);
    if (item instanceof AudioClip && needsPreparedClipAudio(item)) {
      const prepared = options.preparedAudioByClipId?.get(cell.id);
      if (!prepared) throw new Error('Prepare the original recording before launching this clip.');
      registerPreparedClipAudio(compileData, item, prepared);
    }
    if (!Number.isFinite(durationBeats) || durationBeats <= 0)
      throw new Error('Set a finite positive clip duration.');
    if (
      item instanceof AudioClip &&
      !audioClipFadesFit(item.getFadeIn(), item.getFadeOut(), durationBeats * secondsPerBeat)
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
    const collect = (notes: NoteList) => {
      const occurrences = new Map<object, string>();
      const privateEvents = new Map<Note, string>();
      const trackTarget = compileData.getTrackInstrumentId(cell.trackId);
      const events = prepareLocalEvents(
        cell,
        notes,
        durationBeats,
        trackTarget === undefined ? undefined : Number(trackTarget),
        arrangementTargets,
        allowEmptyCycle,
        options.liveOrchestra !== undefined,
        options.liveOrchestra?.acceptedTrackTargets?.get(cell.trackId),
        (note) => {
          const occurrence = resolveSoundOccurrence(note);
          if (!occurrence) return undefined;
          if (!sourceMachine || !options.privateMachines)
            throw new Error('This Clips host cannot bind a private Machine instrument.');
          const group = occurrence.groupId ?? note;
          let id = occurrences.get(group);
          if (id === undefined) {
            id = JSON.stringify([cell.id, occurrences.size]);
            occurrences.set(group, id);
          }
          privateEvents.set(note, id);
          return { kind: 'self', occurrenceId: id };
        },
      );
      if (sourceMachine && privateEvents.size) {
        privateNotes.set(cell.id, {
          trackId: cell.trackId,
          ownerId: (options.getSourceIdentity ?? getPortableSourceId)(sourceMachine),
          notes: privateEvents,
        });
      }
      let readerEntry: AudioClipRenderedEntry | null | undefined;
      if (options.sharedOrchestra && item instanceof AudioClip) {
        if (events.length !== 1)
          throw new Error('Shared playback requires one finite Clip reader.');
        const reader = events[0]!;
        readerEntry = getAudioClipRenderedEntry({
          outputSampleRate: sampleRate,
          durationSeconds: reader.pfields[6]!,
          enteredSeconds: reader.pfields[5]!,
        });
      }
      if (readerEntry === null)
        throw new Error('The Clip reader has no remaining prepared output frames.');
      totalEvents += events.length;
      for (const event of events) totalFields += event.pfields.length;
      if (totalEvents > MAX_RUNTIME_SCORE_EVENTS || totalFields > MAX_RUNTIME_SCORE_TOTAL_PFIELDS) {
        throw new Error('Launch fewer clips or reduce the number of events and p-fields.');
      }
      prepared.push({
        clipId: cell.id,
        groupId: cell.groupId,
        trackId: cell.trackId,
        durationBeats,
        loop: cell.mode === 'loop',
        ...(item instanceof AudioClip && { audioReader: true as const }),
        ...(readerEntry && { readerEntry }),
        events,
      });
    };
    return { collect, cleanup: () => track.clearScoreObjects() };
  };

  function* launchCells() {
    for (const { sceneId, clipId, allowEmptyCycle = false } of clips) {
      const scene = data.getClips().getScene(sceneId);
      const cell = scene?.cells.find(
        (entry): entry is OccupiedCell => entry.kind === 'clip' && entry.id === clipId,
      );
      if (!cell) throw new Error('The requested clip no longer exists in its scene.');
      if (selected.has(clipId)) throw new Error('Choose each clip once per launch.');
      selected.add(clipId);
      yield { cell, allowEmptyCycle, sceneName: scene!.name };
    }
  }

  function clipError(error: unknown, cell: OccupiedCell, sceneName: string): Error {
    const message = error instanceof Error ? error.message : String(error);
    return new Error(
      `Clips playback could not prepare "${cell.item.getName()}" in "${sceneName}". ${message}`,
      { cause: error },
    );
  }

  const generate = (compileData: CompileData, scoreOptions: ScoreGenerationOptions) => {
    for (const { cell, allowEmptyCycle, sceneName } of launchCells()) {
      try {
        const { collect, cleanup } = prepareEvents(compileData, cell, allowEmptyCycle);
        try {
          collect(score.generateForCSD(compileData, 0, -1, scoreOptions));
        } finally {
          cleanup();
        }
      } catch (error) {
        throw clipError(error, cell, sceneName);
      }
    }
  };
  const generateAsync = async (compileData: CompileData, scoreOptions: ScoreGenerationOptions) => {
    for (const { cell, allowEmptyCycle, sceneName } of launchCells()) {
      try {
        const { collect, cleanup } = prepareEvents(compileData, cell, allowEmptyCycle);
        try {
          assertClipPreparationCurrent(options);
          const notes = await score.generateForCSDAsync(compileData, 0, -1, scoreOptions);
          assertClipPreparationCurrent(options);
          collect(notes);
        } finally {
          cleanup();
        }
      } catch (error) {
        throw clipError(error, cell, sceneName);
      }
    }
  };
  const finish = (
    compiled: CompiledClips,
    cachedTargets?: ReadonlySet<number>,
  ): ClipPlaybackPreparation => {
    const targets = cachedTargets ?? emittedTargets!;
    const available = new Set([
      ...acceptedColdTargets,
      ...(options.liveOrchestra?.acceptedTrackTargets?.values() ?? []),
    ]);
    const dormant = compiled.startup.liveOrchestra?.definitions.filter(({ dormant }) => dormant);
    const instrumentNumbers = dormant?.length
      ? new Set([
          ...Array.from(targets).filter((id) => !dormant.some((d) => d.publicId === id)),
          ...dormant.filter((d) => available.has(d.publicId)).map((d) => d.publicId),
        ])
      : targets;
    for (const clip of prepared) {
      for (const event of clip.events) {
        if (!event.target && !instrumentNumbers.has(Math.trunc(event.pfields[0]!))) {
          throw new Error(`Instrument ${event.pfields[0]} did not generate a playable definition.`);
        }
      }
    }
    const startupDependencySignature = cachedTargets
      ? compiled.startupDependencySignature
      : `Clips tempo ${bpm}\n${compiled.startupDependencySignature}`;
    return {
      eligible: true,
      startup: compiled.startup,
      startupDependencySignature,
      instrumentNumbers,
      tempo: [{ beat: 0, bpm, linear: false }],
      clips: prepared.map((clip) => {
        const plan = privateNotes.get(clip.clipId);
        if (!plan) return clip;
        const privateMachines = createSharedMachinePlanBuilder(
          context,
          {
            csdText: compiled.startup.csdText,
            machineTables: compiled.startup.machineTables,
            dependencySignature: startupDependencySignature,
          },
          options.acceptedPrivateMachineInstruments,
        );
        for (const [note, id] of plan.notes) {
          privateMachines.capture(
            { id, ownerId: plan.ownerId, trackId: plan.trackId },
            resolveSoundOccurrence(note)!,
          );
        }
        return { ...clip, privateMachinePlan: privateMachines.finish(startupDependencySignature) };
      }),
    };
  };
  return { snapshot, configure, generate, generateAsync, finish };
}

function clipPreparationError(error: unknown): ClipPlaybackPreparation {
  return {
    eligible: false,
    reason: error instanceof Error ? error.message : String(error),
    ...(error instanceof Error &&
      error.cause instanceof MissingClipInstrumentError && {
        missingInstrument: Math.trunc(error.cause.target),
      }),
  };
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
        false,
        options.liveMixer,
        options.liveOrchestra,
      ),
    );
  } catch (error) {
    return clipPreparationError(error);
  }
}

function assertClipPreparationCurrent(options: ClipPlaybackOptions): void {
  if (options.isCurrent?.() === false) throw new Error('Clip preparation was cancelled.');
}

function selectedClipMachines(data: BlueData, clips: readonly ClipPlaybackSelection[]): Machine[] {
  const machines: Machine[] = [];
  for (const { sceneId, clipId } of clips) {
    const scene = data.getClips().getScene(sceneId);
    const cell = scene?.cells.find(
      (entry): entry is OccupiedCell => entry.kind === 'clip' && entry.id === clipId,
    );
    if (!cell) throw new Error('The requested clip no longer exists in its scene.');
    if (cell.item instanceof AudioClip) continue;
    const reference = inspectSoundObjectReferences(data, cell.item);
    if (!reference.ok) throw new Error(reference.message);
    if (reference.source instanceof Machine) machines.push(reference.source);
  }
  return machines;
}

function clipStartupUsesInstrument(
  data: BlueData,
  matches: (instrument: Instrument) => boolean,
): boolean {
  return (
    data
      .getArrangement()
      .getArrangement()
      .some(({ enabled, instr }) => enabled && matches(instr)) ||
    data.getScore().some(
      (group) =>
        group instanceof TrackLayerGroup &&
        group.some((track) => {
          const instrument = track.getInstrument();
          return !!instrument && matches(instrument) && instrument.isEnabled();
        }),
    )
  );
}

/**
 * Prepares the same clip cycles using the asynchronous realtime orchestra compiler used by Track instruments.
 * @param data - Canonical project containing the clips.
 * @param clips - Occupied cells in launch order.
 * @param options - Resolved audio layout and optional mixer metering.
 * @param session - JavaScript session for on-load scripts and generation. Creates a temporary session when needed.
 * @param runtimeClient - Host Java runtime for Java-backed scripts and instruments.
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
  let ownedSession: JavaScriptSession | undefined;
  try {
    assertClipPreparationCurrent(options);
    const machines = selectedClipMachines(data, clips);
    const needsJava =
      machines.some((machine) => machine.usesJavaRuntime()) ||
      (!compiled &&
        clipStartupUsesInstrument(data, (instrument) => instrument instanceof PythonInstrument));
    if (needsJava && !runtimeClient) {
      runtimeClient = await options.ensureJavaRuntime?.();
      assertClipPreparationCurrent(options);
    }
    if (
      !session &&
      (machines.some(
        (machine) =>
          machine.hasCustomScore() &&
          machine.getScoreMode() === 'SCRIPT' &&
          machine.getLanguageType() === 'JAVASCRIPT',
      ) ||
        (!compiled &&
          clipStartupUsesInstrument(
            data,
            (instrument) => instrument instanceof JavaScriptInstrument,
          )))
    ) {
      await initializeJavaScriptRuntime();
      assertClipPreparationCurrent(options);
      session = ownedSession = new JavaScriptSession();
    }
    const plan = clipPlan(data, clips, options);
    // The Clips score is synthetic. Initialize script definitions from the
    // authored Score and Live graph in the same session used for generation.
    if (session || (needsJava && runtimeClient)) {
      const scriptProject = data.deepCopy('history');
      if (needsJava && runtimeClient)
        await scriptProject.processOnLoadAsync(session, runtimeClient);
      else scriptProject.processOnLoad(session);
      assertClipPreparationCurrent(options);
    }
    if (compiled) {
      const { compileData, mixer } = createRenderSnapshot(
        plan.snapshot,
        session,
        runtimeClient,
        options.layoutManifest,
        options.liveMixer,
        // Recreate the startup reservations before allocating audio readers.
        // Otherwise a reader can target a dormant instrument's public number.
        compiled.startup.liveOrchestra ? options.liveOrchestra : undefined,
      );
      compileData.setMixerEnabled(mixer.isEnabled());
      configureCompileChannels(compileData, getNchnls(plan.snapshot));
      plan.configure(compileData);
      try {
        await plan.generateAsync(compileData, {
          trackLayerMuteSoloMode: getEffectiveTrackLayerMuteSoloMode(
            plan.snapshot,
            mixer.isEnabled(),
          ),
        });
        return plan.finish(compiled, compiled.instrumentNumbers);
      } finally {
        disposeJavaScriptCompileState(compileData);
      }
    }
    const startup = await buildRuntimeClipCSDAsync(
      plan.snapshot,
      plan.configure,
      options.emitMetering ?? false,
      options.layoutManifest,
      plan.generateAsync,
      session,
      runtimeClient,
      options.liveMixer,
      options.liveOrchestra,
    );
    assertClipPreparationCurrent(options);
    return plan.finish(startup);
  } catch (error) {
    return clipPreparationError(error);
  } finally {
    ownedSession?.dispose();
  }
}
