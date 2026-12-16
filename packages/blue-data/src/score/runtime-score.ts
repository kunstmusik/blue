import {
  setExternalMachineExecutor,
  type ExternalMachineExecutor,
} from '../sound-objects/external';
import { isStartupFunctionTable } from './startup-function-table';
import type { BlueData } from '../blue-data';
import { parseJavaDecimal } from '../automation/java-decimal';
import type { Parameter } from '../automation/parameter';
import { usesScoreAudioClipTable } from '../blue-data/csd-audio-clip-score';
import { getEffectiveTrackLayerMuteSoloMode } from '../blue-data/csd-disk-pruning';
import { copyMixerRuntimeIdentities, getNchnls } from '../blue-data/csd-parameter-score';
import type { LiveMixerCompileOptions } from '../mixer/live-mixer-plan';
import { resolveMixerGateIntent } from '../mixer/mute-solo-policy';
import {
  buildRuntimeScoreCSD,
  buildSharedRuntimeScoreCSDAsync,
  buildSharedLiveOnlyCSD,
  type RenderCsdResult,
} from '../blue-data/csd-policy';
import { PythonInstrument } from '../instruments/python-instrument';
import { JavaScriptInstrument } from '../instruments/javascript-instrument';
import { GenericInstrument } from '../instruments/generic-instrument';
import type { Instrument } from '../instruments/instrument';
import {
  initializeJavaScriptRuntime,
  JavaScriptSession,
  setJavaScriptSession,
} from '../javascript-runtime';
import {
  machineTableRegistry,
  type SharedMachineTableBank,
} from '../blue-data/shared-machine-table-bank';
import type { BlueSynthBuilder } from '../instruments/blue-synth-builder';
import {
  createSharedMachinePlanBuilder,
  type SharedMachinePlan,
} from '../blue-data/shared-machine-plan';
import type { CompileData } from '../compile-data';
import { resolveSoundOccurrence } from '../sound-objects/sound-occurrences';
import { Instance } from '../sound-objects/instance';
import { Machine } from '../sound-objects/machine';
import { PythonProcessor } from '../note-processors/python-processor';
import { Comment } from '../sound-objects/comment';
import type { NoteList } from '../sound-objects/note-list';
import { JMask } from '../sound-objects/j-mask';
import { JavaScriptObject } from '../sound-objects/javascript-object';
import { PatternObject } from '../sound-objects/pattern-object';
import { TrackerObject } from '../sound-objects/tracker-object';
import type { JavaRuntimeClientContract } from '../java-runtime';
import { buildMixerRouteGraph } from '../mixer/mute-solo-policy';
import { AddProcessor } from '../note-processors/add-processor';
import { MultiplyProcessor } from '../note-processors/multiply-processor';
import type { NoteProcessorChain } from '../note-processors/note-processor-chain';
import { GenericScore } from '../sound-objects/generic-score';
import { PianoRoll } from '../sound-objects/piano-roll';
import { PolyObject } from '../sound-objects/poly-object';
import { TimeBehavior } from '../sound-objects/time-behavior';
import { CurveType } from '../time/curve-type';
import { TempoPoint } from '../time/tempo-point';
import { createConstantPlaybackContext, TimeContext } from '../time/time-context';
import {
  getTempoMapFromScoreText,
  getTempoScore,
  readAudioClipScoreTempo,
  scanScoreLineComments,
} from '../utilities/csd-render';
import { AudioClip } from './audio/audio-clip';
import {
  getAudioClipPlaybackDurationBeats,
  getAudioClipScoreInterval,
  getAudioClipRenderedEntry,
  type AudioClipRenderedEntry,
} from './audio/audio-clip-timing';
import type { AudioLayoutManifest } from './audio/audio-layout';
import {
  getOriginalTrackTarget,
  getRuntimeScoreEventKey,
  getSharedScoreEventOwner,
  getSharedMachineOccurrenceId,
  MAX_RUNTIME_SCORE_EVENTS,
  MAX_RUNTIME_SCORE_PFIELDS,
  MAX_RUNTIME_SCORE_TOTAL_PFIELDS,
  RUNTIME_SCORE_NUMBER,
  type RuntimePianoRollSource,
  type RuntimeTrackTarget,
  type SharedScoreSource,
  type SharedScoreScope,
  setRuntimeScoreSources,
  setSharedScoreSources,
} from './runtime-score-provenance';
import type { Score } from './score';
import { prepareClipAudioReaders, registerPreparedClipAudio } from './track/track-audio-playback';
import { retainSharedStartupTracks } from './shared-startup-tracks';
import type { LiveOrchestraCompileOptions } from '../blue-data/live-orchestra-plan';
import { TrackLayerGroup } from './track/track-layer-group';
import { replaceTrackInstrumentP1 } from './score-generation-options';

/** A tempo point in project beat coordinates, with the segment curve to the next point. */
export interface RuntimeScoreTempoPoint {
  /** Zero-based beat position. */
  readonly beat: number;
  /** Finite positive beats per minute. */
  readonly bpm: number;
  /** Enables interpolation of seconds per beat to the next point when true. */
  readonly linear: boolean;
}

/** One finite generated Score event suitable for tracked dispatch. */
export interface RuntimeScoreEvent {
  /** Stable session key for the authoring placement, note, and generation derivation. */
  readonly key: string;
  /** Zero-based onset in project beats. */
  readonly startBeat: number;
  /** End in project beats, strictly greater than the onset. */
  readonly endBeat: number;
  /** Finite numeric p-fields in order, including p1–p3, up to the Csound 7 event limit of 32,767. */
  readonly pfields: readonly number[];
  /** Original p1 and assignability for Track notes in a live Orchestra session. */
  readonly trackTarget?: RuntimeTrackTarget;
}

/** Detached startup output and complete scheduled Score, or the reason to use established playback. */
export type RuntimeScorePreparation =
  | {
      /** The portable project content qualifies for runtime scheduling. */
      readonly eligible: true;
      /** Realtime CSD and bindings containing orchestra and generated startup infrastructure only. */
      readonly startup: RenderCsdResult;
      /** Structural startup dependencies, including mixer routes and excluding mutable control values. */
      readonly startupDependencySignature: string;
      /** Selected playback start in project beats. */
      readonly startBeat: number;
      /** Explicit render end or effective Score extent in project beats. */
      readonly endBeat: number;
      /** Finite duration after dispatch ends, measured on the engine clock in seconds. */
      readonly tailSeconds: number;
      /** Effective playback tempo in increasing project beat order. */
      readonly tempo: readonly RuntimeScoreTempoPoint[];
      /** Scheduled events in onset order, including voices behind muted mixer routes. Equal onsets keep generation order. */
      readonly events: readonly RuntimeScoreEvent[];
    }
  | {
      /** The project must use established playback or retain its current runtime revision. */
      readonly eligible: false;
      /** Actionable reason the candidate is ineligible. */
      readonly reason: string;
    };

/** Options for portable runtime Score preparation. */
export interface RuntimeScoreOptions {
  /** Emit realtime mixer metering bindings when enabled. Defaults to false. */
  readonly emitMetering?: boolean;
  /** Render-time host audio layout when applicable. */
  readonly layoutManifest?: AudioLayoutManifest | null;
  /** Negotiated options for the host-native interactive mixer. */
  readonly liveMixer?: LiveMixerCompileOptions;
  /** Optionally attempt an ordered source layout in a negotiated shared Score and Clips session. */
  readonly liveOrchestra?: LiveOrchestraCompileOptions;
  /**
   * Supplies unique session IDs for canonical placements and notes before they are copied.
   * Omit it for object identity within one graph or supply the host's history identity across graphs.
   */
  readonly getSourceIdentity?: (node: object) => string;
}

/** Score event with its original source, independent of the assigned orchestra target. */
export interface SharedScoreEvent extends RuntimeScoreEvent {
  /** Final explicit destination. Private events carry a compile-local p1 token and require occurrence binding. */
  readonly target: SharedScoreEventTarget;
  /** Durable Track ID, or `null` for material outside all Tracks. */
  readonly trackId: string | null;
  /** Zero-based position in the generated Score before sorting by onset. */
  readonly sourceOrder: number;
  /** Indicates a continuous file-backed reader that may be entered mid-span. */
  readonly reader: boolean;
  /** Half-open numeric reader entry in project-rate frames, when this event has a reader. */
  readonly readerEntry?: AudioClipRenderedEntry;
}

/** Instrument destination selected after all Score transforms and processors. */
export type SharedScoreEventTarget =
  | {
      /** Uses an installed Arrangement, Track or reader target. */
      readonly kind: 'ordinary';
    }
  | {
      /** Uses a private voice that must bind an adopted occurrence. */
      readonly kind: 'self';
      /** ID of the matching occurrence in the detached private Machine plan. */
      readonly occurrenceId: string;
    };

/** Full-orchestra startup and the detached Score revision, or an eligibility diagnostic. */
export type SharedScorePreparation =
  | {
      /** The Score qualifies for preparation in the original orchestra. */
      readonly eligible: true;
      /** Realtime CSD and bindings for the compiled orchestra and startup infrastructure. */
      readonly startup: RenderCsdResult;
      /** Csound performs the complete embedded Score when this mode is present. */
      readonly scoreSource?: 'csound';
      /** The startup is for Live input and cannot accept sequenced playback. The host supplies the legacy BLUE_LIVE macros. */
      readonly liveOnly?: true;
      /** Structural startup dependencies, including mixer routes and excluding mutable values. */
      readonly startupDependencySignature: string;
      /** Gate state of the installed mixer when new unused Track strips were left out of a shared revision. */
      readonly startupGateIntent?: ReturnType<typeof resolveMixerGateIntent>;
      /** Selected playback start in project beats. */
      readonly startBeat: number;
      /** Explicit render end or effective tracked extent in beats. Stock playback ends in Csound. */
      readonly endBeat: number;
      /** Finite duration in seconds after Score dispatch ends. */
      readonly tailSeconds: number;
      /** Effective tracked tempo or the stock Score's clock when expressible as one tempo map. */
      readonly tempo: readonly RuntimeScoreTempoPoint[];
      /** Scheduled events in onset order, including masked audio-mode Tracks. */
      readonly events: readonly SharedScoreEvent[];
      /** Durable Track IDs in project order, including empty and muted Tracks. */
      readonly trackIds: readonly string[];
      /** Resources needed by surviving private Machine events, absent for an ordinary Score. */
      readonly privateMachinePlan?: SharedMachinePlan;
      /** Original numeric definitions emitted in the compiled orchestra. */
      readonly instrumentNumbers: ReadonlySet<number>;
      /** Indicates that the Score has an authored upper playback bound. */
      readonly bounded: boolean;
    }
  | {
      /** The Score must use an established playback path or retain its current source. */
      readonly eligible: false;
      /** Actionable reason this Score or compiled graph cannot be prepared. */
      readonly reason: string;
    };

/** Host observations and optional private readers for shared Score generation. */
export interface SharedScoreOptions extends RuntimeScoreOptions {
  /** Complete installed inventory for warm preparation. Omit only for a new session. */
  readonly installedMachineTables?: readonly SharedMachineTableBank[];
  /** Original Track order when preparing a revision against a running host. New note-only Tracks reuse the existing graph. */
  readonly startupTrackIds?: readonly string[];
  /** Resolved playback paths for processed AudioClips, keyed by the supplied source identity. */
  readonly preparedAudioBySourceKey?: ReadonlyMap<string, string>;
  /** Installed startup for a reader-only extension of the same unchanged Score revision. */
  readonly readerExtensionOf?: RenderCsdResult;
  /** Earlier reader window start in project beats for a backwards seek in the same session. */
  readonly audioWindowStartBeat?: number;
  /** Override the reader window end in project beats. Use -1 for a Clips-first Score join. */
  readonly audioWindowEndBeat?: number;
  /** Host-owned isolated JavaScript session. When omitted, preparation opens and closes its own session as needed. */
  readonly javaScriptSession?: JavaScriptSession;
  /** Called before preparing active Machines. A host must not implicitly rerun their scripts on failure. */
  readonly onMachinePreparation?: () => void;
  /** Host-owned Java score evaluator for asynchronous Machine sources. */
  readonly javaRuntimeClient?: JavaRuntimeClientContract | null;
  /** Acquires the project Java adapter only when active Score work requires it. */
  readonly ensureJavaRuntime?: () => Promise<JavaRuntimeClientContract | undefined>;
  /** Request-local execution of active EXTERNAL Machine sources. Omit to reject external execution. */
  readonly executeExternalMachine?: ExternalMachineExecutor;
  /** Accepted private instrument source overlays keyed by canonical Machine identity. */
  readonly acceptedPrivateMachineInstruments?: ReadonlyMap<string, BlueSynthBuilder>;
}

// Keep raw output private and only as long as the installed revision needs it.
// A reader extension rebuilds the CSD but must not resample stateful generators.
const generatedByStartup = new WeakMap<
  RenderCsdResult,
  { notes: ReadonlyMap<string, NoteList>; instruments: ReadonlyMap<string, string> }
>();

const PORTABLE_SOURCE_IDS = new WeakMap<object, string>();
let nextPortableSourceId = 1;

export function getPortableSourceId(node: object): string {
  let id = PORTABLE_SOURCE_IDS.get(node);
  if (id === undefined) {
    id = String(nextPortableSourceId++);
    PORTABLE_SOURCE_IDS.set(node, id);
  }
  return id;
}

function readGlobalTempo(globalScore: string): RuntimeScoreTempoPoint[] {
  const directives = globalScore
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean);
  if (!directives.length) return [];
  const [opcode, ...fields] = directives[0]!.split(/\s+/);
  if (
    directives.length !== 1 ||
    opcode !== 't' ||
    !fields.length ||
    fields.length % 2 !== 0 ||
    fields.some((field) => !RUNTIME_SCORE_NUMBER.test(field) || !Number.isFinite(Number(field)))
  ) {
    throw new Error('Runtime Score supports a single numeric global tempo statement.');
  }

  // The general TempoMap loader sorts its points. Csound reads the authored order.
  const points: RuntimeScoreTempoPoint[] = [];
  for (let index = 0; index < fields.length; index += 2) {
    const beat = Number(fields[index]);
    const bpm = Number(fields[index + 1]);
    if (bpm <= 0 || (index === 0 ? beat !== 0 : beat <= points[points.length - 1]!.beat)) {
      throw new Error(
        'Global tempo requires positive BPM and ordered beats starting at zero for Runtime Score.',
      );
    }
    points.push({ beat, bpm, linear: true });
  }
  return points;
}

export function readRuntimeScoreTempo(
  data: BlueData,
  mode: 'shared' | 'clips' | 'score' | 'audition' = 'shared',
): RuntimeScoreTempoPoint[] {
  const clips = mode === 'clips';
  const restrictRange = !clips && mode !== 'audition';
  const authoredScore = data.getGlobalOrcSco().getGlobalSco();
  let inBlockComment = false;
  const global = readGlobalTempo(
    mode !== 'score'
      ? authoredScore
          .split(/\r?\n/)
          .map((line) => {
            const scanned = scanScoreLineComments(line, inBlockComment);
            inBlockComment = scanned.inBlockComment;
            return scanned.text;
          })
          .filter((line) =>
            clips ? /^t(?:\s|[+\-0-9.]|$)/.test(line) : !isStartupFunctionTable(line),
          )
          .join('\n')
      : authoredScore,
  );
  const projectTempo = data.getScore().getTimeContext().getTempoMap();
  const project = projectTempo.isEnabled()
    ? projectTempo.getTempoPoints().map((point) => ({
        beat: point.beat,
        bpm: point.tempo,
        linear: point.curveType === CurveType.LINEAR,
      }))
    : null;
  if (global.length) {
    // Whole-CSD playback rebases note times, but emits the global statement verbatim.
    if (
      restrictRange &&
      data.getRenderStartTime() !== 0 &&
      global.some((point) => point.bpm !== global[0]!.bpm)
    ) {
      throw new Error(
        'Global tempo changes at a nonzero playback start require whole-CSD playback.',
      );
    }
    // Both statements reach Csound when the project tempo is enabled.
    if (
      project &&
      (project.length !== global.length ||
        project.some((point, index) => {
          const next = project[index + 1];
          const authored = global[index]!;
          return (
            point.beat !== authored.beat ||
            point.bpm !== authored.bpm ||
            (!point.linear && next !== undefined && point.bpm !== next.bpm)
          );
        }))
    ) {
      throw new Error('Global and project tempo statements must agree for Runtime Score playback.');
    }
  }
  const tempo = project ?? (global.length ? global : [{ beat: 0, bpm: 60, linear: false }]);

  if (
    tempo.length > 1024 ||
    tempo[0]?.beat !== 0 ||
    tempo.some(
      ({ beat, bpm }, index) =>
        !Number.isFinite(beat) ||
        !Number.isFinite(bpm) ||
        bpm <= 0 ||
        (index > 0 && beat <= tempo[index - 1]!.beat),
    )
  ) {
    throw new Error(
      'Runtime Score requires finite positive tempo and unique ordered beats starting at zero.',
    );
  }
  if (restrictRange && project && global.length === 0) {
    const start = data.getRenderStartTime();
    const end = data.getRenderEndTime();
    // getTempoScore emits only the initial BPM for the legacy open range [0, 0].
    if (start === 0 && end === 0) return [{ beat: 0, bpm: project[0]!.bpm, linear: false }];

    for (let i = 1; i < project.length; i++) {
      const left = project[i - 1]!;
      const right = project[i]!;
      if (!left.linear || left.bpm === right.bpm) continue;
      // Whole-CSD samples BPM at a clipped marker. The full Score clock
      // interpolates seconds per beat, so its elapsed time would differ.
      if ((left.beat < start && start < right.beat) || (left.beat < end && end < right.beat)) {
        throw new Error(
          'The playback range cuts a linear project tempo ramp. Move the boundary to a tempo point or use whole-CSD playback.',
        );
      }
    }
  }
  return tempo;
}

function getRuntimeVoiceBody(instrument: Instrument): string | undefined {
  if (
    !(instrument instanceof GenericInstrument) ||
    Object.getPrototypeOf(instrument) !== GenericInstrument.prototype ||
    instrument.getGlobalOrc().trim() ||
    instrument.getGlobalSco().trim() ||
    instrument.getOpcodeList().getOpcodes().length > 0 ||
    /[\r\n]/.test(instrument.getName())
  ) {
    return undefined;
  }
  return instrument.getText().trim().replace(/\r\n/g, '\n');
}

function qualifyInstrument(instrument: Instrument): void {
  const body = getRuntimeVoiceBody(instrument);
  const oscillator =
    body &&
    /^aout oscili p([1-9]\d{0,4}), p([1-9]\d{0,4})\n(?:outs|blueMixerOut) aout, aout$/.exec(body);
  if (
    !oscillator ||
    !oscillator
      .slice(1)
      .every((value) => Number(value) >= 4 && Number(value) <= MAX_RUNTIME_SCORE_PFIELDS)
  ) {
    throw new Error(`Runtime Score does not qualify the instrument "${instrument.getName()}".`);
  }
}

const MAX_RUNTIME_SCORE_AUTOMATION_CHANNELS = 256;
const MAX_RUNTIME_SCORE_AUTOMATION_POINTS = 65_536;
const MAX_RUNTIME_SCORE_CHANNEL_NAME_BYTES = 63;
const MAX_RUNTIME_SCORE_RESOLUTION_BYTES = 256;
const RUNTIME_SCORE_TEXT_ENCODER = new TextEncoder();
const RUNTIME_SCORE_TEXT_DECODER = new TextDecoder('utf-8', { fatal: false });

function isPositiveSafeIntegerText(value: string): boolean {
  if (!RUNTIME_SCORE_NUMBER.test(value)) return false;
  const parsed = Number(value);
  return Number.isSafeInteger(parsed) && parsed > 0;
}

function isPositiveFiniteNumberText(value: string): boolean {
  if (!RUNTIME_SCORE_NUMBER.test(value)) return false;
  const parsed = Number(value);
  return Number.isFinite(parsed) && parsed > 0;
}

function isAsciiPrintable(text: string): boolean {
  for (let i = 0; i < text.length; i++) {
    const code = text.charCodeAt(i);
    if (code < 0x20 || code > 0x7e) return false;
  }
  return true;
}

function qualifyRuntimeScoreProject(data: BlueData, interactiveMixer: boolean): void {
  if (
    data.getGlobalOrcSco().getGlobalOrc().trim() ||
    data.getTableSet().getTables().trim() ||
    data.getOpcodeList().getOpcodes().length > 0
  ) {
    throw new Error(
      'Runtime Score does not qualify project orchestra text, tables, or user-defined opcodes.',
    );
  }
  const properties = data.getProjectProperties();
  if (
    getNchnls(data) !== 2 ||
    !isPositiveSafeIntegerText(properties.sampleRate) ||
    !isPositiveSafeIntegerText(properties.ksmps) ||
    (properties.useZeroDbFS && !isPositiveFiniteNumberText(properties.zeroDbFS))
  ) {
    throw new Error('Runtime Score requires stereo playback with a valid realtime audio format.');
  }

  for (const assignment of data.getArrangement().getArrangement()) {
    if (!assignment.enabled) continue;
    if (
      !/^[1-9]\d*$/.test(assignment.arrangementId) ||
      !Number.isSafeInteger(Number(assignment.arrangementId))
    ) {
      throw new Error('Runtime Score requires positive integer instrument targets.');
    }
    if (assignment.instr == null) {
      throw new Error(
        `Runtime Score requires an instrument for arrangement target "${assignment.arrangementId}".`,
      );
    }
    qualifyInstrument(assignment.instr);
  }

  const mixer = data.getMixer();
  if (mixer.isEnabled()) {
    const channels = [
      ...mixer.getAllSourceChannels(),
      ...mixer.getSubChannels(),
      mixer.getMaster(),
    ];
    const graph = buildMixerRouteGraph(mixer);
    if (
      !graph.acyclic ||
      graph.hasUnresolvedRoutes ||
      channels.some((channel) => channel.getEffectsChain().length > 0) ||
      (!interactiveMixer &&
        channels.some(
          (channel) => channel.getPreEffects().length > 0 || channel.getPostEffects().length > 0,
        ))
    ) {
      throw new Error(
        interactiveMixer
          ? 'Runtime Score requires resolved acyclic interactive mixer routing.'
          : 'Runtime Score requires resolved acyclic mixer routing with no effects or sends.',
      );
    }
  }
}

export function qualifyRuntimeScoreProcessors(chain: NoteProcessorChain): void {
  for (const processor of chain.getProcessors()) {
    const isArithmetic =
      (processor instanceof AddProcessor &&
        Object.getPrototypeOf(processor) === AddProcessor.prototype) ||
      (processor instanceof MultiplyProcessor &&
        Object.getPrototypeOf(processor) === MultiplyProcessor.prototype);
    if (
      !isArithmetic ||
      !['4', '5'].includes(processor.getPfield()) ||
      !Number.isFinite(Number(processor.getVal()))
    ) {
      throw new Error('Runtime Score qualifies finite Add and Multiply processors for p4 and p5.');
    }
  }
}

function qualifyPlacement(
  object: SharedNotePlacement | PolyObject | Instance,
  context: TimeContext,
  qualifyProcessors = qualifyRuntimeScoreProcessors,
): void {
  const start = object.getStartTime().toBeats(context);
  const duration = object.getSubjectiveDuration().toBeats(context);
  const repeat = object.getRepeatPoint()?.toBeats(context) ?? 0;
  if (
    !Number.isFinite(start) ||
    start < 0 ||
    !Number.isFinite(duration) ||
    duration < 0 ||
    !Number.isFinite(repeat)
  ) {
    throw new Error(
      'Runtime Score requires finite nonnegative placements and finite repeat points.',
    );
  }
  qualifyProcessors(object.getNoteProcessorChain());
}

function qualifyScore(score: Score): PianoRoll[] {
  const rolls: PianoRoll[] = [];
  const context = score.getTimeContext();
  qualifyRuntimeScoreProcessors(score.getNoteProcessorChain());

  function addItem(item: unknown): void {
    if (!(item instanceof PianoRoll) || Object.getPrototypeOf(item) !== PianoRoll.prototype) {
      throw new Error('Runtime Score currently qualifies PianoRoll objects.');
    }
    qualifyPlacement(item, context);
    rolls.push(item);
  }

  for (const group of score) {
    if (group instanceof PolyObject) {
      if (
        Object.getPrototypeOf(group) !== PolyObject.prototype ||
        group.getTimeBehavior() !== TimeBehavior.NONE
      ) {
        throw new Error('Runtime Score qualifies untransformed Sound Object layer groups.');
      }
      qualifyPlacement(group, context);
      for (const layer of group) {
        qualifyRuntimeScoreProcessors(layer.getNoteProcessorChain());
        for (const item of layer) addItem(item);
      }
    } else if (
      group instanceof TrackLayerGroup &&
      Object.getPrototypeOf(group) === TrackLayerGroup.prototype
    ) {
      for (const track of group) {
        qualifyRuntimeScoreProcessors(track.getNoteProcessorChain());
        const instrument = track.getInstrument();
        if (instrument?.isEnabled()) qualifyInstrument(instrument);
        for (const item of track) addItem(item);
      }
    } else {
      throw new Error('Runtime Score does not qualify this layer group.');
    }
  }
  return rolls;
}

function qualifyTemplate(
  roll: PianoRoll,
  noteTemplate: string,
  fields: ReadonlySet<string>,
  allowFractionalTargets: boolean,
): void {
  const template = /^i\s*(\S+)\s+<START>\s+<DUR>\s+(\S+(?:\s+\S+)*)$/.exec(noteTemplate.trim());
  const target = template?.[1];
  const authoredTarget = target === '<INSTR_ID>' ? roll.getInstrumentId().trim() : target;
  const values = template?.[2]?.split(/\s+/) ?? [];
  if (values.length + 3 > MAX_RUNTIME_SCORE_PFIELDS) {
    throw new Error('Runtime Score supports at most 32,767 numeric p-fields per note.');
  }
  if (
    !authoredTarget ||
    !(allowFractionalTargets ? /^[1-9]\d*(?:\.\d+)?$/ : /^[1-9]\d*$/).test(authoredTarget) ||
    values.length < 2 ||
    /[\r\n]/.test(noteTemplate.trim()) ||
    values.some(
      (value) =>
        !RUNTIME_SCORE_NUMBER.test(value) &&
        value !== '<FREQ>' &&
        !(value.startsWith('<') && value.endsWith('>') && fields.has(value.slice(1, -1))),
    )
  ) {
    throw new Error('Runtime Score requires a finite numeric PianoRoll instrument and template.');
  }
}

export function qualifyRuntimeScoreRollNotes(
  rolls: readonly PianoRoll[],
  context: TimeContext,
  allowFractionalTargets = false,
  allowLocalPickups = false,
): void {
  let upperEventCount = 0;
  for (const roll of rolls) {
    const rollFieldNames = new Set(
      roll.getFieldDefinitions().map((fieldDef) => fieldDef.getFieldName()),
    );
    qualifyTemplate(roll, roll.getNoteTemplate(), rollFieldNames, allowFractionalTargets);
    let rawEnd = 0;
    for (const note of roll.getNotes()) {
      const fields = new Set(note.getFields().map((field) => field.getFieldDef().getFieldName()));
      qualifyTemplate(
        roll,
        note.getNoteTemplate() || roll.getNoteTemplate(),
        fields,
        allowFractionalTargets,
      );
      if (
        !Number.isFinite(note.start) ||
        (!allowLocalPickups && note.start < 0) ||
        !Number.isFinite(note.duration) ||
        note.duration <= 0
      ) {
        throw new Error('Runtime Score requires finite PianoRoll starts and positive durations.');
      }
      rawEnd = Math.max(rawEnd, note.start + note.duration);
    }
    let occurrences = 1;
    if (
      rawEnd > 0 &&
      (roll.getTimeBehavior() === TimeBehavior.REPEAT ||
        roll.getTimeBehavior() === TimeBehavior.REPEAT_CLASSIC)
    ) {
      const repeat = roll.getRepeatPoint()?.toBeats(context) ?? -1;
      occurrences = Math.ceil(
        roll.getSubjectiveDuration().toBeats(context) / (repeat > 0 ? repeat : rawEnd),
      );
    }
    upperEventCount += Math.max(1, occurrences) * roll.getNoteCount();
    if (upperEventCount > MAX_RUNTIME_SCORE_EVENTS) {
      throw new Error('Runtime Score exceeds the available event capacity.');
    }
  }
}

export function copyRuntimeScoreSourceKeys(
  rolls: readonly PianoRoll[],
  copiedRolls: readonly PianoRoll[],
  getIdentity: (node: object) => string,
): ReadonlyMap<PianoRoll, RuntimePianoRollSource> {
  const sources = new Map<PianoRoll, RuntimePianoRollSource>();
  const budget = { remainingFields: MAX_RUNTIME_SCORE_TOTAL_PFIELDS };
  copiedRolls.forEach((roll, index) => {
    const source = rolls[index]!;
    const originalNotes = source.getNotes();
    const noteKeys = new Map(
      roll.getNotes().map((note, noteIndex) => [note, getIdentity(originalNotes[noteIndex]!)]),
    );
    sources.set(roll, { placementKey: getIdentity(source), noteKeys, budget });
  });
  return sources;
}

function validateRuntimeAutomationChannels(parameters: readonly Parameter[]): void {
  let activeChannels = 0;
  let totalPoints = 0;
  const seenNames = new Set<string>();

  for (const parameter of parameters) {
    if (!parameter.isAutomationEnabled() || parameter.getPointCount() < 2) {
      continue;
    }

    activeChannels += 1;
    if (activeChannels > MAX_RUNTIME_SCORE_AUTOMATION_CHANNELS) {
      throw new Error(
        `Runtime Score supports at most ${MAX_RUNTIME_SCORE_AUTOMATION_CHANNELS} active automation channels.`,
      );
    }

    const name = parameter.getCompilationVarName() ?? '';
    const nameBytes = RUNTIME_SCORE_TEXT_ENCODER.encode(name);
    if (
      name.length === 0 ||
      name.includes('\0') ||
      nameBytes.length > MAX_RUNTIME_SCORE_CHANNEL_NAME_BYTES ||
      RUNTIME_SCORE_TEXT_DECODER.decode(nameBytes) !== name
    ) {
      throw new Error(
        'Runtime Score requires valid 1–63 byte UTF-8 automation channel names without NUL.',
      );
    }
    if (seenNames.has(name)) {
      throw new Error(`Runtime Score requires unique automation channel names ("${name}").`);
    }
    seenNames.add(name);

    const resolutionText = parameter.getResolutionText();
    const parsedResolution = parseJavaDecimal(resolutionText);
    if (
      resolutionText.length === 0 ||
      resolutionText.length > MAX_RUNTIME_SCORE_RESOLUTION_BYTES ||
      !isAsciiPrintable(resolutionText) ||
      !parsedResolution.ok ||
      parsedResolution.value.canonicalText !== resolutionText
    ) {
      throw new Error(
        `Runtime Score requires canonical ASCII automation resolution up to ${MAX_RUNTIME_SCORE_RESOLUTION_BYTES} bytes.`,
      );
    }

    const points = parameter.getPoints();
    totalPoints += points.length;
    if (totalPoints > MAX_RUNTIME_SCORE_AUTOMATION_POINTS) {
      throw new Error(
        `Runtime Score supports at most ${MAX_RUNTIME_SCORE_AUTOMATION_POINTS} total automation points.`,
      );
    }

    let previousBeat = -1;
    for (const point of points) {
      if (
        !Number.isFinite(point.time) ||
        point.time < 0 ||
        point.time <= previousBeat ||
        !Number.isFinite(point.value)
      ) {
        throw new Error(
          'Runtime Score requires finite automation values and strictly increasing nonnegative beat times.',
        );
      }
      previousBeat = point.time;
    }
  }
}

/**
 * Checks the first-release playback allowlist, then prepares a detached complete Score and startup CSD.
 *
 * Generation uses the existing project timing context from zero. The returned start/end window
 * and effective playback tempo are independent of the generated notes and stay in project beats.
 * A global tempo statement must have ordered beats and match any enabled project tempo map.
 * A varying global tempo is supported when playback starts at beat zero. With project tempo alone,
 * a selected range boundary inside a changing linear ramp requires whole-CSD playback.
 * The canonical project, its XML, and its whole-CSD generation are unchanged.
 *
 * @param data - Canonical composition to snapshot.
 * @param options - Optional host layout, metering and session identity resolution.
 * @returns The prepared playback inputs or the reason to use the existing playback path.
 */
export function prepareRuntimeScore(
  data: BlueData,
  options: RuntimeScoreOptions = {},
): RuntimeScorePreparation {
  try {
    qualifyRuntimeScoreProject(data, options.liveMixer !== undefined);
    const score = data.getScore();
    const tempo = readRuntimeScoreTempo(data, 'score');
    const rolls = qualifyScore(score);
    qualifyRuntimeScoreRollNotes(rolls, score.getTimeContext());

    const snapshot = data.deepCopy('history');
    if (options.liveMixer)
      copyMixerRuntimeIdentities(data.getMixer(), snapshot.getMixer(), options.liveMixer);
    const snapshotScore = snapshot.getScore();
    snapshotScore.getTimeContext().setSampleRate(score.getTimeContext().getSampleRate());
    const copiedRolls = qualifyScore(snapshotScore);
    const sources = copyRuntimeScoreSourceKeys(
      rolls,
      copiedRolls,
      options.getSourceIdentity ?? getPortableSourceId,
    );
    const compiled = buildRuntimeScoreCSD(
      snapshot,
      (compileData) => {
        setRuntimeScoreSources(compileData, sources);
      },
      options.emitMetering,
      options.layoutManifest,
      undefined,
      false,
      options.liveMixer,
    );

    if (options.liveMixer && !compiled.startup.liveMixer) {
      qualifyRuntimeScoreProject(data, false);
    }

    const startBeat = snapshot.getRenderStartTime();
    const renderEnd = snapshot.getRenderEndTime();
    const openEndedRenderRange = renderEnd < 0 || (startBeat === 0 && renderEnd === 0);
    const mixer = snapshot.getMixer();
    const tailBeats = mixer.isEnabled() ? mixer.getExtraRenderTime() : 0;
    if (
      !Number.isFinite(startBeat) ||
      startBeat < 0 ||
      !Number.isFinite(renderEnd) ||
      (!openEndedRenderRange && renderEnd < startBeat) ||
      !Number.isFinite(tailBeats) ||
      tailBeats < 0
    ) {
      throw new Error(
        'Runtime Score requires a finite render range and a mixer tail between 0 and 60 seconds.',
      );
    }

    validateRuntimeAutomationChannels(compiled.startup.parameters ?? []);

    if (compiled.events.length > MAX_RUNTIME_SCORE_EVENTS) {
      throw new Error('Runtime Score exceeds the available event capacity.');
    }
    const events: RuntimeScoreEvent[] = [];
    const keys = new Set<string>();
    let extent = startBeat;
    for (const note of compiled.events) {
      const key = getRuntimeScoreEventKey(note);
      if (key === undefined || keys.has(key)) {
        throw new Error('Runtime Score requires unique provenance for each generated event.');
      }
      keys.add(key);
      const onset = note.getStartTime();
      const duration = note.getSubjectiveDuration();
      const end = onset + duration;
      const pfields = Array.from({ length: note.getPCount() }, (_, index) =>
        Number(note.getPField(index + 1)),
      );
      pfields[1] = onset;
      pfields[2] = duration;
      const target = pfields[0]!;
      if (
        note.isTiedNote() ||
        onset < 0 ||
        !(end > onset) ||
        !Number.isFinite(end) ||
        pfields.some((value) => !Number.isFinite(value)) ||
        !Number.isSafeInteger(target) ||
        target <= 0 ||
        !compiled.enabledTargets.has(target)
      ) {
        throw new Error(
          'Runtime Score requires finite numeric events, positive durations, and enabled instrument targets.',
        );
      }
      extent = Math.max(extent, end);
      events.push({ key, startBeat: onset, endBeat: end, pfields });
    }
    events.sort((first, second) => first.startBeat - second.startBeat);
    const endBeat = openEndedRenderRange ? extent : renderEnd;
    const global = snapshot.getGlobalOrcSco().getGlobalSco();
    const projectClock = snapshotScore.getTimeContext().getTempoMap();
    // Use the emitted tempo table, including the legacy zero end and bounded end splice.
    const clock = getTempoMapFromScoreText(
      global.trim() ||
        (projectClock.isEnabled() ? getTempoScore(projectClock, startBeat, renderEnd) : ''),
    );
    const relativeEnd = endBeat - startBeat;
    const tailSeconds =
      clock && tailBeats > 0
        ? clock.beatsToSeconds(relativeEnd + tailBeats) - clock.beatsToSeconds(relativeEnd)
        : tailBeats;
    if (!Number.isFinite(tailSeconds) || tailSeconds < 0 || tailSeconds > 60) {
      throw new Error('Runtime Score requires a mixer tail between 0 and 60 seconds.');
    }
    return {
      eligible: true,
      startup: compiled.startup,
      startupDependencySignature: compiled.startupDependencySignature,
      startBeat,
      endBeat,
      tailSeconds,
      tempo,
      events,
    };
  } catch (error) {
    return { eligible: false, reason: error instanceof Error ? error.message : String(error) };
  }
}

type SharedNotePlacement =
  | Machine
  | PianoRoll
  | GenericScore
  | JavaScriptObject
  | JMask
  | PatternObject
  | TrackerObject;

function collectSharedPlacements(data: BlueData, context: TimeContext) {
  const score = data.getScore();
  const placements: {
    item: SharedNotePlacement | AudioClip;
    trackId: string | null;
    instances: readonly Instance[];
  }[] = [];
  const trackIds = new Set<string>();
  const activePath = new Set<object>();
  let java = data
    .getArrangement()
    .getArrangement()
    .some(({ enabled, instr }) => enabled && instr instanceof PythonInstrument);
  let javaScript = false;
  let external = false;
  function qualifyProcessors(chain: NoteProcessorChain): void {
    for (const processor of chain.getProcessors()) {
      if (processor instanceof PythonProcessor) {
        java = true;
      } else if (
        !(processor instanceof AddProcessor || processor instanceof MultiplyProcessor) ||
        !/^[1-9]\d*$/.test(processor.getPfield()) ||
        !Number.isFinite(Number(processor.getVal()))
      ) {
        throw new Error('Shared Score requires supported arithmetic or Python note processors.');
      }
    }
  }
  const audioMode =
    getEffectiveTrackLayerMuteSoloMode(data, data.getMixer().isEnabled()) === 'audio';
  const solo = score.some(
    (group) => !(audioMode && group instanceof TrackLayerGroup) && group.hasSoloLayers(),
  );
  const scoreProcessors = score.getNoteProcessorChain();
  qualifyProcessors(scoreProcessors);

  function add(
    item: unknown,
    trackId: string | null,
    instances: readonly Instance[],
    soloOverride?: boolean,
  ): void {
    if (activePath.has(item as object))
      throw new Error('Shared Score contains a cyclic placement path.');
    if (item instanceof AudioClip && trackId !== null) {
      placements.push({ item, trackId, instances });
    } else if (item instanceof Comment) {
      return;
    } else if (item instanceof PolyObject) {
      qualifyPlacement(item, context, qualifyProcessors);
      activePath.add(item);
      const layerSolo = soloOverride ?? item.hasSoloLayers();
      for (const layer of item) {
        if (layer.isMuted() || (layerSolo && !layer.isSolo())) continue;
        qualifyProcessors(layer.getNoteProcessorChain());
        for (const child of layer) add(child, trackId, instances);
      }
      activePath.delete(item);
    } else if (item instanceof Instance) {
      qualifyPlacement(item, context, qualifyProcessors);
      const source = item.getSoundObject();
      if (!source) return;
      activePath.add(item);
      add(source, trackId, [...instances, item], soloOverride);
      activePath.delete(item);
    } else if (
      item instanceof PianoRoll ||
      item instanceof GenericScore ||
      item instanceof JavaScriptObject ||
      item instanceof JMask ||
      item instanceof PatternObject ||
      item instanceof TrackerObject ||
      item instanceof Machine
    ) {
      const activeProcessors =
        item instanceof Machine && item.getOutputMode() === 'AUDIO' ? () => {} : qualifyProcessors;
      qualifyPlacement(item, context, activeProcessors);
      java ||= item instanceof Machine && item.usesJavaRuntime();
      javaScript ||=
        item instanceof JavaScriptObject ||
        (item instanceof Machine &&
          item.hasCustomScore() &&
          item.getScoreMode() === 'SCRIPT' &&
          item.getLanguageType() === 'JAVASCRIPT');
      external ||=
        item instanceof Machine &&
        item.hasCustomScore() &&
        item.getScoreMode() === 'SCRIPT' &&
        item.getLanguageType() === 'EXTERNAL';
      placements.push({ item, trackId, instances });
    } else {
      throw new Error('Unsupported Score placement for shared playback.');
    }
  }

  for (const group of score) {
    if (group instanceof TrackLayerGroup) {
      for (const track of group) {
        const trackId = track.getUniqueId();
        if (trackIds.has(trackId)) throw new Error('Shared playback requires unique Track IDs.');
        trackIds.add(trackId);
        const instrument = track.getInstrument();
        java ||= instrument instanceof PythonInstrument && instrument.isEnabled();
        if (!audioMode && (track.isMuted() || (solo && !track.isSolo()))) continue;
        const trackProcessors = track.getNoteProcessorChain();
        qualifyProcessors(trackProcessors);
        for (const item of track) {
          if (
            item instanceof AudioClip &&
            (trackProcessors.getProcessors().length || scoreProcessors.getProcessors().length)
          ) {
            throw new Error(
              'Remove the Track and Score note processors before using shared AudioClip playback.',
            );
          }
          add(item, trackId, []);
        }
      }
    } else if (group instanceof PolyObject) {
      add(group, null, [], solo);
    } else {
      throw new Error('Shared playback requires Track or Sound Object groups.');
    }
  }
  return { placements, trackIds, java, javaScript, external };
}

export function createSharedAuditionContext(data: BlueData): TimeContext {
  const context = new TimeContext(data.getScore().getTimeContext());
  const tempo = context.getTempoMap();
  const points = readRuntimeScoreTempo(data, 'audition');
  tempo.reset();
  for (const { beat, bpm, linear } of points) {
    const curve = linear ? CurveType.LINEAR : CurveType.CONSTANT;
    if (beat === 0) tempo.setTempoPoint(0, 0, bpm, curve);
    else tempo.addTempoPoint(new TempoPoint(beat, bpm, curve));
  }
  tempo.setEnabled(true);
  return context;
}

function sharedPlaybackContext(data: BlueData, tempo: readonly RuntimeScoreTempoPoint[]) {
  const bpm = tempo[0]!.bpm;
  if (tempo.some((point) => point.bpm !== bpm)) {
    throw new Error('Shared playback requires a constant tempo.');
  }
  return createConstantPlaybackContext(data.getScore().getTimeContext(), bpm);
}

function selectSharedScoreAudioReaders(
  data: BlueData,
  context: TimeContext,
  secondsPerBeat: number,
  startBeat: number,
  endBeat: number,
  audition = false,
): AudioClip[] {
  const score = data.getScore();
  const bounded = endBeat >= 0 && (data.getRenderStartTime() !== 0 || endBeat !== 0);
  const eventMode =
    getEffectiveTrackLayerMuteSoloMode(data, data.getMixer().isEnabled()) === 'event';
  const solo = eventMode && score.some((group) => group.hasSoloLayers());
  const clips: AudioClip[] = [];
  for (const group of score) {
    if (!(group instanceof TrackLayerGroup)) continue;
    for (const track of group) {
      // In Audio mode these events still run through the mixer while the strip is gated.
      if (eventMode && (track.isMuted() || (solo && !track.isSolo()))) continue;
      for (const clip of track) {
        if (!(clip instanceof AudioClip)) continue;
        const start = clip.getStartTime().toBeats(context);
        if (bounded && start >= endBeat) continue;
        const end = audition
          ? (getAudioClipScoreInterval(clip, context, startBeat, endBeat)?.end ?? startBeat)
          : start + getAudioClipPlaybackDurationBeats(clip, context, secondsPerBeat);
        if (end <= startBeat) continue;
        clips.push(clip);
      }
    }
  }
  return clips;
}

/**
 * Selects Track AudioClips that need shared Score readers. Clips retain their complete intervals
 * so returns and seeks can enter them at the correct source and fade phase.
 * @param data - Project supplying the Track selection, effective tempo and playback end.
 * @param startBeat - Lower edge in project beats. Defaults to the selected playback start.
 * @param endBeat - Exclusive upper edge in project beats. Defaults to the selected playback end.
 * Use -1 for an open-ended window.
 * @throws If the project cannot supply a constant effective playback tempo.
 */
export function collectSharedScoreAudioReaders(
  data: BlueData,
  startBeat = data.getRenderStartTime(),
  endBeat = data.getRenderEndTime(),
): AudioClip[] {
  const tempo = readRuntimeScoreTempo(data);
  return selectSharedScoreAudioReaders(
    data,
    sharedPlaybackContext(data, tempo),
    60 / tempo[0]!.bpm,
    startBeat,
    endBeat,
  );
}

function requiresSharedJavaScript(data: BlueData): boolean {
  const seen = new Set<object>();
  function containsJavaScript(item: unknown): boolean {
    if (typeof item !== 'object' || item === null || seen.has(item)) return false;
    seen.add(item);
    if (item instanceof JavaScriptObject) return true;
    if (item instanceof Instance) return containsJavaScript(item.getSoundObject());
    return item instanceof PolyObject && item.some((layer) => layer.some(containsJavaScript));
  }

  return (
    data
      .getArrangement()
      .getArrangement()
      .some(({ enabled, instr }) => enabled && instr instanceof JavaScriptInstrument) ||
    data.getScore().some((group) => {
      if (
        group instanceof TrackLayerGroup &&
        group.some((track) => {
          const instrument = track.getInstrument();
          return instrument instanceof JavaScriptInstrument && instrument.isEnabled();
        })
      )
        return true;
      return (
        (group instanceof PolyObject || group instanceof TrackLayerGroup) &&
        group.some((layer) => layer.some(containsJavaScript))
      );
    })
  );
}

/**
 * Prepares a shared Score with JavaScript SoundObjects and enabled Arrangement or Track
 * instruments. Scripts share one isolated session with authored on-load definitions.
 * Reader extensions reuse installed output without initializing QuickJS.
 * @param data - Project to read after runtime initialization.
 * @param options - Shared Score identities and audio dependencies.
 * @param isCurrent - Host authority check after asynchronous initialization. Returning false cancels generation.
 * @returns A complete shared revision or a scoped diagnostic. Does not start audio.
 */
export async function prepareSharedScoreAsync(
  data: BlueData,
  options: SharedScoreOptions = {},
  isCurrent: () => boolean = () => true,
): Promise<SharedScorePreparation> {
  return prepareSharedScoreWithClock(data, options, isCurrent, false);
}

export async function prepareSharedScoreWithClock(
  data: BlueData,
  options: SharedScoreOptions,
  isCurrent: () => boolean,
  audition: boolean,
): Promise<SharedScorePreparation> {
  try {
    if (!isCurrent()) return { eligible: false, reason: 'Score preparation was cancelled.' };
    const tempo = readRuntimeScoreTempo(data, audition ? 'audition' : 'shared');
    const context = audition
      ? createSharedAuditionContext(data)
      : sharedPlaybackContext(data, tempo);
    const inventory = collectSharedPlacements(data, context);
    if (inventory.placements.some(({ item }) => item instanceof Machine))
      options.onMachinePreparation?.();
    const javaRuntimeClient =
      options.javaRuntimeClient ??
      (inventory.java ? await options.ensureJavaRuntime?.() : undefined);
    if (!isCurrent()) return { eligible: false, reason: 'Score preparation was cancelled.' };
    const asynchronous =
      inventory.external || (inventory.java && (!options.readerExtensionOf || !!javaRuntimeClient));
    const needsJavaScript = inventory.javaScript || requiresSharedJavaScript(data);
    let session = options.javaScriptSession;
    const ownsSession = !session && needsJavaScript && !options.readerExtensionOf;
    if (ownsSession) {
      await initializeJavaScriptRuntime();
      if (!isCurrent()) return { eligible: false, reason: 'Score preparation was cancelled.' };
      session = new JavaScriptSession();
    }
    try {
      const prepared = await compileSharedScore(
        data,
        { ...options, javaRuntimeClient },
        session,
        audition,
        asynchronous,
        isCurrent,
      );
      return isCurrent()
        ? prepared
        : { eligible: false, reason: 'Score preparation was cancelled.' };
    } finally {
      if (ownsSession) session?.dispose();
    }
  } catch (error) {
    return { eligible: false, reason: error instanceof Error ? error.message : String(error) };
  }
}

/**
 * Compiles the original orchestra with numeric shared playback entry points and derives the Score
 * revision from a detached full-range copy. JavaScript SoundObjects and enabled JavaScript
 * instruments require {@link prepareSharedScoreAsync}, even after QuickJS initialization.
 * Reader extensions can reuse installed output synchronously. Does not change the project.
 * @param data - Canonical composition to snapshot.
 * @param options - Stable source identities and host-observed audio dependencies.
 * @returns The startup graph, Track catalog and finite events, or a fallback diagnostic.
 */
export function prepareSharedScore(
  data: BlueData,
  options: SharedScoreOptions = {},
): SharedScorePreparation {
  try {
    const tempo = readRuntimeScoreTempo(data);
    const inventory = collectSharedPlacements(data, sharedPlaybackContext(data, tempo));
    if (
      !options.readerExtensionOf &&
      (inventory.java ||
        inventory.javaScript ||
        inventory.external ||
        requiresSharedJavaScript(data))
    ) {
      return {
        eligible: false,
        reason: 'Use prepareSharedScoreAsync for script-backed Score objects and instruments.',
      };
    }
    return compileSharedScore(data, options) as SharedScorePreparation;
  } catch (error) {
    return { eligible: false, reason: error instanceof Error ? error.message : String(error) };
  }
}

function compileSharedScore(
  data: BlueData,
  options: SharedScoreOptions,
  session?: JavaScriptSession,
  audition = false,
  asynchronous = false,
  isCurrent: () => boolean = () => true,
): SharedScorePreparation | Promise<SharedScorePreparation> {
  try {
    const tempo = readRuntimeScoreTempo(data, audition ? 'audition' : 'shared');
    const bpm = tempo[0]!.bpm;
    const context = audition
      ? createSharedAuditionContext(data)
      : sharedPlaybackContext(data, tempo);
    const audioReaders = new Set(
      selectSharedScoreAudioReaders(
        data,
        context,
        60 / bpm,
        options.audioWindowStartBeat ?? data.getRenderStartTime(),
        options.audioWindowEndBeat ?? data.getRenderEndTime(),
        audition,
      ),
    );
    const original = collectSharedPlacements(data, context);
    const snapshot = data.deepCopy('history');
    if (options.liveMixer)
      copyMixerRuntimeIdentities(data.getMixer(), snapshot.getMixer(), options.liveMixer);
    const projectedMixer =
      options.startupTrackIds && retainSharedStartupTracks(data, snapshot, options.startupTrackIds);
    const snapshotScore = snapshot.getScore();
    snapshotScore.setTimeContext(context);
    const { placements } = collectSharedPlacements(snapshot, context);
    const rolls = original.placements.flatMap(({ item }) =>
      item instanceof PianoRoll ? [item] : [],
    );
    // Local pickups are valid when placement yields a nonnegative absolute onset.
    qualifyRuntimeScoreRollNotes(rolls, context, true, true);
    const getIdentity = options.getSourceIdentity ?? getPortableSourceId;
    const budget = { remainingFields: MAX_RUNTIME_SCORE_TOTAL_PFIELDS };
    const placementKeys = new Set<string>();
    const retained = options.readerExtensionOf && generatedByStartup.get(options.readerExtensionOf);
    const instruments = new Map(retained?.instruments);
    const sharedSources: SharedScoreScope = { sources: new Map(), instances: new Map() };
    const cachedSources: SharedScoreSource[] = [];
    const preparedAudio = new Map<AudioClip, string>();
    placements.forEach(({ item, trackId, instances }, index) => {
      const canonical = original.placements[index]!;
      const source = canonical.item;
      if (source instanceof AudioClip && !audioReaders.has(source)) return;
      const sourceKey = getIdentity(source);
      const placementKey = instances.length
        ? JSON.stringify([...canonical.instances.map(getIdentity), sourceKey])
        : sourceKey;
      if (!sourceKey.trim() || placementKeys.has(placementKey)) {
        throw new Error('Shared playback requires a unique identity for each Score placement.');
      }
      placementKeys.add(placementKey);
      const owner = {
        trackId,
        reader: item instanceof AudioClip,
        ...(source instanceof Machine && { machineId: sourceKey, placementKey }),
      };
      let scope = sharedSources;
      for (const instance of instances) {
        let nested = scope.instances.get(instance);
        if (!nested) {
          nested = { sources: new Map(), instances: new Map() };
          scope.instances.set(instance, nested);
        }
        scope = nested;
      }
      const sourceState: SharedScoreSource = {
        placementKey,
        owner,
        machineName: source instanceof Machine ? source.getName() : undefined,
        generated: retained?.notes.get(placementKey),
      };
      cachedSources.push(sourceState);
      scope.sources.set(item, sourceState);
      if (item instanceof PianoRoll && source instanceof PianoRoll) {
        const notes = source.getNotes();
        const noteKeys = new Map(item.getNotes().map((note, i) => [note, getIdentity(notes[i]!)]));
        sourceState.piano = { placementKey, noteKeys, budget, owner };
      }
      if (item instanceof AudioClip && usesScoreAudioClipTable(item)) {
        const path = options.preparedAudioBySourceKey?.get(placementKey);
        if (!path)
          throw new Error(`Prepare the Score audio on Track ${trackId} for shared playback.`);
        preparedAudio.set(item, path);
      }
    });

    // Optional Orchestra capacity can cause a second compile of the same snapshot.
    // Reuse script output but give the new event list a fresh field budget.
    const configure = (compileData: CompileData) => {
      budget.remainingFields = MAX_RUNTIME_SCORE_TOTAL_PFIELDS;
      if (session) setJavaScriptSession(compileData, session);
      setExternalMachineExecutor(compileData, options.executeExternalMachine);
      setSharedScoreSources(
        compileData,
        sharedSources,
        budget,
        instruments,
        !!options.readerExtensionOf,
      );
      prepareClipAudioReaders(
        compileData,
        options.startupTrackIds ?? original.trackIds,
        context,
        60 / bpm,
        audition,
      );
      for (const [clip, path] of preparedAudio) registerPreparedClipAudio(compileData, clip, path);
    };

    const complete = (
      compiled: ReturnType<typeof buildRuntimeScoreCSD>,
    ): SharedScorePreparation => {
      const startBeat = snapshot.getRenderStartTime();
      const renderEnd = snapshot.getRenderEndTime();
      const bounded = renderEnd >= 0 && (startBeat !== 0 || renderEnd !== 0);
      const mixer = snapshot.getMixer();
      const tailBeats = mixer.isEnabled() ? mixer.getExtraRenderTime() : 0;
      const tailSeconds = audition
        ? context.beatsToSeconds(renderEnd + tailBeats) - context.beatsToSeconds(renderEnd)
        : tailBeats * (60 / bpm);
      if (
        !Number.isFinite(startBeat) ||
        startBeat < 0 ||
        !Number.isFinite(renderEnd) ||
        (bounded && renderEnd <= startBeat) ||
        !Number.isFinite(tailSeconds) ||
        tailSeconds < 0 ||
        tailSeconds > 60
      ) {
        throw new Error(
          'Shared playback requires a finite render range and a mixer tail between 0 and 60 seconds.',
        );
      }
      validateRuntimeAutomationChannels(compiled.startup.parameters ?? []);
      if (compiled.events.length > MAX_RUNTIME_SCORE_EVENTS) {
        throw new Error('Shared Score exceeds the available event capacity.');
      }

      const keys = new Set<string>();
      const tables = machineTableRegistry(
        options.installedMachineTables ??
          (options.readerExtensionOf ? (options.readerExtensionOf.machineTables ?? []) : undefined),
      );
      const machineNames = new Map(
        cachedSources.map(({ owner, machineName }) => [owner.machineId, machineName]),
      );
      const privateMachines = createSharedMachinePlanBuilder(
        context,
        {
          csdText: compiled.startup.csdText,
          dependencySignature: compiled.startupDependencySignature,
        },
        options.acceptedPrivateMachineInstruments,
        tables,
      );
      let extent = startBeat;
      const events = [...compiled.events].flatMap((note, sourceOrder): SharedScoreEvent[] => {
        const key = getRuntimeScoreEventKey(note);
        const owner = getSharedScoreEventOwner(note);
        if (key === undefined || owner === undefined || keys.has(key)) {
          throw new Error(
            'Shared playback requires unique ownership and provenance for every Score event.',
          );
        }
        keys.add(key);
        const occurrence = resolveSoundOccurrence(note);
        const trackTarget =
          !occurrence && options.liveOrchestra ? getOriginalTrackTarget(note) : undefined;
        const overlay =
          trackTarget?.assignable && owner.trackId !== null
            ? options.liveOrchestra?.acceptedTrackTargets?.get(owner.trackId)
            : undefined;
        const pfields = note
          .toScoreText()
          .slice(1)
          .split('\t')
          .map((field, index) => {
            const value =
              index === 0 &&
              overlay !== undefined &&
              !compiled.enabledTargets.has(Math.trunc(Number(field)))
                ? (replaceTrackInstrumentP1(field, overlay) ?? field)
                : field;
            if (!RUNTIME_SCORE_NUMBER.test(value)) {
              throw new Error('Shared playback requires numeric Score event fields.');
            }
            return Number(value);
          });
        const [target, onset, duration] = pfields;
        const authoredEnd = onset! + duration!;
        const eventStart = audition ? Math.max(startBeat, onset!) : onset!;
        const eventEnd = audition
          ? Math.min(owner.automation ? Infinity : renderEnd, authoredEnd)
          : authoredEnd;
        if (audition && (authoredEnd <= startBeat || (!owner.automation && onset! >= renderEnd)))
          return [];
        const occurrenceId = occurrence && getSharedMachineOccurrenceId(note);
        if (
          note.isTiedNote() ||
          onset! < 0 ||
          !(eventEnd > eventStart) ||
          !Number.isFinite(eventEnd) ||
          pfields.some((value) => !Number.isFinite(value)) ||
          pfields.length > MAX_RUNTIME_SCORE_PFIELDS ||
          (!occurrenceId && !compiled.enabledTargets.has(Math.trunc(target!)))
        ) {
          throw new Error(
            'Shared playback requires finite positive Score intervals and enabled instrument targets.',
          );
        }
        const inRange = !bounded || eventStart < renderEnd;
        if (occurrence && (!occurrenceId || !owner.machineId))
          throw new Error('Shared private event has no Machine occurrence owner.');
        if (occurrence && occurrenceId && owner.machineId) {
          if (!inRange) return [];
          privateMachines.capture(
            { id: occurrenceId, ownerId: owner.machineId, trackId: owner.trackId },
            occurrence,
            onset!,
            duration!,
            machineNames.get(owner.machineId),
          );
        }
        if (!owner.automation) extent = Math.max(extent, eventEnd);
        if (audition && owner.reader)
          pfields[5] =
            pfields[5]! + context.beatsToSeconds(eventStart) - context.beatsToSeconds(onset!);
        if (audition) {
          pfields[1] = eventStart;
          pfields[2] = eventEnd - eventStart;
        }
        const readerEntry = owner.reader
          ? getAudioClipRenderedEntry({
              outputSampleRate: Number(snapshot.getProjectProperties().sampleRate),
              durationSeconds: pfields[6]!,
              enteredSeconds: pfields[5]!,
            })
          : undefined;
        if (owner.reader && !readerEntry)
          throw new Error('The Score reader has no remaining prepared output frames.');
        return [
          {
            key,
            target: occurrenceId ? { kind: 'self', occurrenceId } : { kind: 'ordinary' },
            trackId: owner.trackId,
            reader: owner.reader,
            sourceOrder,
            startBeat: eventStart,
            endBeat: eventEnd,
            pfields,
            readerEntry: readerEntry ?? undefined,
            ...(trackTarget ? { trackTarget } : {}),
          },
        ];
      });
      events.sort((a, b) => a.startBeat - b.startBeat);
      const generated = new Map<string, NoteList>();
      for (const source of cachedSources) {
        if (source.generated) generated.set(source.placementKey, source.generated);
      }
      const privateMachinePlan = privateMachines.finish();
      const fixed = tables.finish(compiled.startup, compiled.startupDependencySignature);
      if (generated.size || instruments.size)
        generatedByStartup.set(fixed.startup, { notes: generated, instruments });
      return {
        eligible: true,
        ...fixed,
        ...(projectedMixer && {
          startupGateIntent: resolveMixerGateIntent(mixer, Boolean(compiled.startup.liveMixer)),
        }),
        startBeat,
        endBeat: bounded ? renderEnd : extent,
        bounded,
        tailSeconds,
        tempo,
        events,
        ...(privateMachinePlan.occurrences.length && { privateMachinePlan }),
        trackIds: [...original.trackIds],
        instrumentNumbers: compiled.enabledTargets,
      };
    };

    if (asynchronous) {
      return (async () => {
        if (!options.readerExtensionOf) {
          if (audition) await snapshotScore.processOnLoadAsync(session, options.javaRuntimeClient);
          else await snapshot.processOnLoadAsync(session, options.javaRuntimeClient);
        }
        if (!isCurrent()) throw new Error('Score preparation was cancelled.');
        return complete(
          await buildSharedRuntimeScoreCSDAsync(snapshot, configure, { ...options, session }),
        );
      })();
    }
    if (session && !options.readerExtensionOf) {
      if (audition) snapshotScore.processOnLoad(session);
      else snapshot.processOnLoad(session);
    }
    return complete(
      buildRuntimeScoreCSD(
        snapshot,
        configure,
        options.emitMetering,
        options.layoutManifest,
        undefined,
        true,
        options.liveMixer,
        options.liveOrchestra,
      ),
    );
  } catch (error) {
    return { eligible: false, reason: error instanceof Error ? error.message : String(error) };
  }
}

/**
 * Prepares a stopped managed performance when the authored Score needs ordinary playback.
 * The compiled graph contains startup tables, mixer and instruments, with no detached Score
 * events or Clip readers. Use the project's ordinary realtime options with the built-in
 * BLUE_LIVE orchestra and score macros when launching this host.
 * @param data - Project whose sounding arrangement and mixer will be compiled.
 * @param options - Host mixer, metering and audio layout observations.
 * @param session - Host JavaScript session when required by the arrangement.
 * @param runtimeClient - Host Java adapter when required by the arrangement.
 * @returns The Live-only host and its applied target catalog, or a scoped diagnostic.
 */
export async function prepareSharedLiveOnly(
  data: BlueData,
  options: Pick<SharedScoreOptions, 'emitMetering' | 'layoutManifest' | 'liveMixer'> = {},
  session?: JavaScriptSession,
  runtimeClient?: JavaRuntimeClientContract | null,
): Promise<SharedScorePreparation> {
  try {
    const { result: startup, startupDependencySignature } = await buildSharedLiveOnlyCSD(
      data,
      options.emitMetering ?? false,
      options.layoutManifest,
      session,
      runtimeClient,
      options.liveMixer,
    );
    return {
      eligible: true,
      liveOnly: true,
      startup,
      startupDependencySignature,
      startBeat: 0,
      endBeat: 0,
      bounded: false,
      tailSeconds: 0,
      tempo: [{ beat: 0, bpm: 60, linear: false }],
      events: [],
      trackIds: Array.from(data.getScore()).flatMap((group) =>
        group instanceof TrackLayerGroup ? Array.from(group, (track) => track.getUniqueId()) : [],
      ),
      instrumentNumbers: new Set(
        startup.midiInstrumentTargets.flatMap(({ runtimeInstrumentId }) =>
          String(runtimeInstrumentId)
            .split(',')
            .map((id) => Number(id.trim()))
            .filter((id) => Number.isSafeInteger(id) && id > 0),
        ),
      ),
    };
  } catch (error) {
    return { eligible: false, reason: error instanceof Error ? error.message : String(error) };
  }
}

const STOCK_SCORE_HOST_DECLARATION = [
  ';@blue-score-host-v1',
  ';@blue-score-clips-v2',
  ';@blue-clip-targets',
  ';@blue-score-shared-v1',
  ';@blue-score-shared-stock-v1',
].join('\n');

/**
 * Prepares a Track-free Score for stock Csound playback in the shared project audio owner.
 * The original score text schedules all events and determines completion, including when the
 * duration of an open-ended range cannot be known until Csound parses and performs it.
 * @param data - Project whose selected render range and Track inventory were compiled.
 * @param startup - Result from ordinary realtime playback compilation for the same project and range.
 * @returns A stock Score graph preserving engine bindings, or a reason it cannot be adopted.
 */
export function prepareSharedStockScore(
  data: BlueData,
  startup: RenderCsdResult,
): SharedScorePreparation {
  if (data.getScore().some((group) => group instanceof TrackLayerGroup && group.length > 0)) {
    return {
      eligible: false,
      reason: 'Shared stock Score playback requires a project without Tracks.',
    };
  }
  const startBeat = data.getRenderStartTime();
  const renderEnd = data.getRenderEndTime();
  const bounded = renderEnd >= 0 && (startBeat !== 0 || renderEnd !== 0);
  if (
    !Number.isFinite(startBeat) ||
    startBeat < 0 ||
    !Number.isFinite(renderEnd) ||
    (bounded && renderEnd <= startBeat)
  ) {
    return { eligible: false, reason: 'Shared playback requires a valid finite render range.' };
  }

  const instruments = /^<CsInstruments>\r?\n(?=[\s\S]*?^<\/CsInstruments>)/m.exec(startup.csdText);
  const score = /^<CsScore>\r?\n([\s\S]*?)^<\/CsScore>/m.exec(startup.csdText)?.[1];
  if (!instruments || score === undefined) {
    return { eligible: false, reason: 'The compiled Score or orchestra is missing.' };
  }

  // The candidate clock tracks position for a literal single section. Csound still owns all
  // timing, including tempo inside multiple sections or score preprocessor expansions.
  // A bare terminal end marker in generated CSD does not affect its clock.
  const scoreClock = score.replace(/(?:^|\r?\n)[ \t]*e[ \t]*(?:\r?\n)*$/, '');
  const points = readAudioClipScoreTempo(scoreClock)?.clock.getTempoPoints();
  const tempo =
    points &&
    points.length <= (startBeat > 0 ? 1023 : 1024) &&
    points.every(({ beat }, index) => index === 0 || beat > points[index - 1]!.beat)
      ? points.map(({ beat, tempo: bpm, curveType }) => ({
          beat: beat + startBeat,
          bpm,
          linear: curveType === CurveType.LINEAR,
        }))
      : [{ beat: startBeat, bpm: 60, linear: false }];
  if (startBeat > 0) tempo.unshift({ beat: 0, bpm: tempo[0]!.bpm, linear: false });

  const insertAt = instruments.index + instruments[0].length;
  const csdText = `${startup.csdText.slice(0, insertAt)}${STOCK_SCORE_HOST_DECLARATION}\n${startup.csdText.slice(insertAt)}`;
  return {
    eligible: true,
    scoreSource: 'csound',
    startup: { ...startup, csdText },
    startupDependencySignature: startup.startupDependencySignature ?? startup.csdText,
    startBeat,
    endBeat: bounded ? renderEnd : startBeat,
    bounded,
    tailSeconds: 0,
    tempo,
    events: [],
    trackIds: [],
    instrumentNumbers: new Set(),
  };
}
