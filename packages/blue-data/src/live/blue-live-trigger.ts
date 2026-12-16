import { activeSoundObjectUsesJavaRuntime } from '../blue-data/runtime-policy';
import {
  setExternalMachineExecutor,
  type ExternalMachineExecutor,
} from '../sound-objects/external';
/**
 * Pure Blue Live Manual Trigger preparation service.
 *
 * This module implements the Java-compatible target selection, isolated-copy
 * preparation, synchronous/asynchronous SoundObject generation, Java-compatible
 * `60 / tempo` note scaling, atomic batch merging, and prepared-score-text
 * conversion. The host owns engine submission and external dependency
 * resolution, so this module imports no host (Electron/Node) modules.
 *
 * Java parity reference (see specs/065-blue-live-parity/research.md):
 *   - Selected trigger targets one populated cell regardless of `enabled`.
 *   - Enabled-batch trigger flattens the column-major grid and targets every
 *     enabled cell without row/column exclusivity.
 *   - Both generate from start 0 with no end bound and scale note p2/p3 by
 *     `60 / LiveData.tempo`.
 *
 * Intentional divergences:
 *   - Generate from an isolated copy instead of temporarily mutating the
 *     authored SoundObject TimeBehavior.
 *   - Fail an enabled batch atomically if any member fails.
 *   - Await asynchronous generation when available.
 */
import {
  createSharedMachinePlanBuilder,
  type SharedMachinePlan,
} from '../blue-data/shared-machine-plan';
import type { BlueSynthBuilder } from '../instruments/blue-synth-builder';
import { getPortableSourceId } from '../score/runtime-score';
import {
  containsSound,
  deferSoundInstruments,
  resolveSoundOccurrence,
} from '../sound-objects/sound-occurrences';
import { BlueData } from '../blue-data';
import { LiveData } from '../live-data';
import { LiveObject } from './live-object';
import { LiveObjectBins } from './live-object-bins';
import { CompileData } from '../compile-data';
import { NoteList } from '../sound-objects/note-list';
import { prepareLiveNote } from './prepare-live-note';
import { SoundObject } from '../sound-objects/sound-object';
import { TimeBehavior } from '../sound-objects/time-behavior';
import { TimePosition } from '../time/time-position';
import { TimeDuration } from '../time/time-duration';
import { setScoreStart } from '../utilities/score';
import { disposeJavaScriptCompileState, setJavaScriptSession } from '../javascript-runtime';
import type { JavaScriptSession } from '../javascript-runtime';
import { setJavaRuntimeClient } from '../java-runtime';
import type { JavaRuntimeClientContract } from '../java-runtime';
import {
  isLiveSoundObjectEligible,
  LIVE_MACHINE_OUTPUT_MESSAGE,
} from './live-sound-object-eligibility';

/**
 * Discriminated preparation outcome. A successful preparation returns a
 * {@link PreparedScoreBatch}; any failure returns a {@link TriggerPreparationFailure}.
 */
export type TriggerPreparationResult =
  | {
      /** Discriminant identifying the `prepared` variant. */
      kind: 'prepared';
      /** Prepared score batch for a trigger that generated events. */
      batch: PreparedScoreBatch;
    }
  | {
      /** Discriminant identifying the `failure` variant. */
      kind: 'failure';
      /** Diagnostic describing why trigger preparation failed. */
      failure: TriggerPreparationFailure;
    }
  | {
      /** Discriminant identifying the `empty` variant. */
      kind: 'empty';
      /** Timing and target information from a trigger that generated no events. */
      empty: TriggerEmptyResult;
    };

/** One processed Live note in trigger order, ready for resolution against the sounding orchestra. */
export interface PreparedLiveNote {
  /** Stable ID of the Live cell that generated this note. */
  readonly liveObjectId: string;
  /** Explicit private target for a host supporting grouped Machine voice admission. */
  readonly target?: {
    /** Uses the private occurrence rather than an installed ordinary target. */
    readonly kind: 'self';
    /** ID of the corresponding occurrence in the prepared batch. */
    readonly occurrenceId: string;
  };
  /** Authored Csound instrument name or positive numeric p1, including its fractional instance tag. */
  readonly instrument: number | string;
  /** Relative start in seconds after applying Live tempo. */
  readonly startSeconds: number;
  /** Signed score duration in seconds. A negative value denotes a held or tied note. */
  readonly durationSeconds: number;
  /** Numeric or decoded Csound string values from p4 onward in original order. */
  readonly pfields: readonly (number | string)[];
}

/** Generated Csound score and context for one Blue Live trigger request. */
export interface PreparedScoreBatch {
  /** Stable LiveObject IDs in deterministic column-major target order. */
  targetIds: string[];
  /** Number of targets selected for the request. */
  targetCount: number;
  /** Number of generated score notes in the batch. */
  noteCount: number;
  /** Score text; empty only when the generated note count is zero. */
  scoreText: string;
  /** Complete structured notes in score text order, or an empty array if managed admission is unsupported. */
  rows: readonly PreparedLiveNote[];
  /** Reason the whole batch requires score-text semantics outside managed Live input. */
  managedError?: string;
  /** Resources for private Live notes. The batch requires grouped admission when present. */
  privateMachinePlan?: SharedMachinePlan;
  /** Exactly `60 / tempo`. */
  tempoScale: number;
  /** The tempo used for scaling. */
  tempo: number;
}

/** A valid Blue Live trigger request that produced no score events. */
export interface TriggerEmptyResult {
  /** IDs of the selected cells, in trigger order. */
  targetIds: string[];
  /** Number of selected trigger targets even though no notes were generated. */
  targetCount: number;
  /** Requested tempo in beats per minute. */
  tempo: number;
  /** Multiplier applied to beat-domain timing for this tempo. */
  tempoScale: number;
}

/** Machine-readable category for a Blue Live trigger preparation failure. */
export type TriggerPreparationFailureCode =
  | 'invalid-request'
  | 'target-not-found'
  | 'invalid-tempo'
  | 'runtime-unavailable'
  | 'generation-failed';

/** Reason a Blue Live trigger request could not be prepared for playback. */
export interface TriggerPreparationFailure {
  /** Machine-readable reason for the diagnostic. */
  code: TriggerPreparationFailureCode;
  /** Human-readable diagnostic text. */
  message: string;
  /** Stable ID of the target that failed, when known. */
  targetId?: string;
}

/**
 * Abstract runtime/session injection surface. The main-owned controller
 * supplies concrete Java/JavaScript sessions; pure tests supply fakes. When
 * both are absent, only synchronous generation is attempted.
 */
export interface TriggerRuntimeContext {
  /** Host-provided JavaScript session used while generating score. */
  javaScriptSession?: JavaScriptSession;
  /** Host adapter for Clojure and Jython execution. */
  javaRuntimeClient?: JavaRuntimeClientContract | null;
  /** Acquires Java once when an active selected target needs it. */
  ensureJavaRuntime?: () => Promise<JavaRuntimeClientContract | undefined>;
  /** Checks that the trigger still owns preparation before and after asynchronous work. */
  isCurrent?: () => boolean;
  /** Optionally resolves external Scala files on each selected target's isolated SoundObject. */
  resolveTuningDependencies?: (soundObject: SoundObject) => void;
  /** Installed private-capable orchestra against which to qualify Machine definitions. */
  privateMachineStartup?: {
    /** Installed Csound document used to validate fixed dependencies. */
    readonly csdText: string;
    /** Identity of the fixed orchestra and startup resources used by the trigger. */
    readonly dependencySignature: string;
  };
  /** Canonical model identity used to bind Machine controls across detached graphs. */
  getMachineIdentity?: (machine: SoundObject) => string;
  /** Request-local execution of active EXTERNAL Machine sources. Omit to reject external execution. */
  executeExternalMachine?: ExternalMachineExecutor;
  /** Accepted instrument sources keyed by canonical Machine identity. */
  acceptedPrivateMachineInstruments?: ReadonlyMap<string, BlueSynthBuilder>;
}

/**
 * Trigger mode mirroring the renderer request.
 */
export type TriggerMode = 'selected' | 'enabled';

/**
 * Resolve the target LiveObjects from an isolated project copy in Java
 * column-major order.
 *
 * - `selected` mode resolves exactly one LiveObject by stable `uniqueId`,
 *   regardless of its enabled flag. Returns `target-not-found` when the ID is
 *   absent or the cell has no SoundObject.
 * - `enabled` mode flattens the bins column-major and includes every non-null
 *   LiveObject whose `enabled` flag is true. An empty result is benign.
 */
export function resolveTriggerTargets(
  bins: LiveObjectBins,
  mode: TriggerMode,
  liveObjectId?: string,
):
  | {
      /** Targets belonging to this resolve trigger targets, in stored order. */
      targets: LiveObject[];
    }
  | {
      /** Diagnostic returned when a requested target cannot be resolved. */
      failure: TriggerPreparationFailure;
    } {
  if (mode === 'selected') {
    if (!liveObjectId || liveObjectId.trim() === '') {
      return {
        failure: { code: 'invalid-request', message: 'Missing liveObjectId for selected trigger' },
      };
    }
    const obj = bins.getLiveObjectByUniqueId(liveObjectId);
    if (!obj) {
      return {
        failure: {
          code: 'target-not-found',
          message: `No LiveObject with id ${liveObjectId}`,
          targetId: liveObjectId,
        },
      };
    }
    if (!obj.getSoundObject()) {
      return {
        failure: {
          code: 'target-not-found',
          message: `LiveObject ${liveObjectId} has no SoundObject`,
          targetId: liveObjectId,
        },
      };
    }
    return { targets: [obj] };
  }

  // enabled mode — column-major traversal
  const targets: LiveObject[] = [];
  for (let c = 0; c < bins.getColumnCount(); c++) {
    for (let r = 0; r < bins.getRowCount(); r++) {
      const obj = bins.getLiveObject(c, r);
      if (obj && obj.isEnabled() && obj.getSoundObject()) {
        targets.push(obj);
      }
    }
  }
  return { targets };
}

/**
 * Prepare a trigger batch from an isolated project copy without mutating
 * canonical data. The caller is responsible for deep-copying the project
 * before calling this function.
 *
 * Returns a `prepared`, `empty`, or `failure` outcome. On failure, no partial
 * batch is returned.
 */
export async function prepareTriggerBatch(
  project: BlueData,
  mode: TriggerMode,
  liveObjectId?: string,
  runtime?: TriggerRuntimeContext,
): Promise<TriggerPreparationResult> {
  const liveData = project.getLiveData();
  const tempo = liveData.getTempo();

  if (!Number.isFinite(tempo) || tempo <= 0) {
    return {
      kind: 'failure',
      failure: { code: 'invalid-tempo', message: `Invalid Blue Live tempo: ${tempo}` },
    };
  }

  const bins = liveData.getLiveObjectBins();
  const resolved = resolveTriggerTargets(bins, mode, liveObjectId);
  if ('failure' in resolved) {
    return { kind: 'failure', failure: resolved.failure };
  }

  const targets = resolved.targets;
  const targetIds = targets.map((t) => t.getUniqueId());

  if (targets.length === 0) {
    return {
      kind: 'empty',
      empty: {
        targetIds,
        targetCount: 0,
        tempo,
        tempoScale: 60 / tempo,
      },
    };
  }

  const isCurrent = () => runtime?.isCurrent?.() !== false;
  const cancelled: TriggerPreparationResult = {
    kind: 'failure',
    failure: { code: 'generation-failed', message: 'Live preparation was cancelled.' },
  };
  if (!isCurrent()) return cancelled;
  const javaTarget =
    !runtime?.javaRuntimeClient && runtime?.ensureJavaRuntime
      ? targets.find((target) => activeSoundObjectUsesJavaRuntime(target.getSoundObject()))
      : undefined;
  if (javaTarget && runtime?.ensureJavaRuntime) {
    try {
      const javaRuntimeClient = await runtime.ensureJavaRuntime();
      if (!isCurrent()) return cancelled;
      if (javaRuntimeClient) runtime = { ...runtime, javaRuntimeClient };
    } catch (error) {
      if (!isCurrent()) return cancelled;
      return {
        kind: 'failure',
        failure: {
          code: 'runtime-unavailable',
          message: error instanceof Error ? error.message : String(error),
          targetId: javaTarget.getUniqueId(),
        },
      };
    }
  }
  const context = project.getScore().getTimeContext();
  const tempoScale = 60 / tempo;
  const compileData = createRequestLocalCompileData(project, runtime);

  // Generate each target's notes into one merged NoteList. Generation operates
  // only on the isolated copy: set the copied TimeBehavior to NONE so the
  // generated notes preserve their authored timing, then scale by tempo.
  const merged = new NoteList();
  const rows: PreparedLiveNote[] = [];
  let managedError: string | undefined;
  const privateMachines =
    runtime?.privateMachineStartup &&
    createSharedMachinePlanBuilder(
      { beatsToSeconds: (beats) => beats * tempoScale },
      runtime.privateMachineStartup,
      runtime.acceptedPrivateMachineInstruments,
    );

  try {
    for (const target of targets) {
      if (!isCurrent()) return cancelled;
      const soundObject = target.getSoundObject();
      if (!soundObject) {
        return {
          kind: 'failure',
          failure: {
            code: 'target-not-found',
            message: `LiveObject ${target.getUniqueId()} has no SoundObject`,
            targetId: target.getUniqueId(),
          },
        };
      }

      if (!isLiveSoundObjectEligible(soundObject)) {
        return {
          kind: 'failure',
          failure: {
            code: 'generation-failed',
            message: LIVE_MACHINE_OUTPUT_MESSAGE,
            targetId: target.getUniqueId(),
          },
        };
      }

      try {
        runtime?.resolveTuningDependencies?.(soundObject);
      } catch (error) {
        return {
          kind: 'failure',
          failure: {
            code: 'generation-failed',
            message: error instanceof Error ? error.message : String(error),
            targetId: target.getUniqueId(),
          },
        };
      }

      // Override the copied TimeBehavior to NONE so applyTimeBehavior inside
      // generateForCSD does not scale/repeat the notes. We then apply our own
      // tempo scaling afterward.
      const originalTimeBehavior = soundObject.getTimeBehavior();
      if (containsSound(soundObject)) deferSoundInstruments(compileData);
      soundObject.setTimeBehavior(TimeBehavior.NONE);

      try {
        let notes: NoteList;
        try {
          if (typeof soundObject.generateForCSDAsync === 'function') {
            notes = await soundObject.generateForCSDAsync(context, compileData, 0, -1);
          } else {
            notes = soundObject.generateForCSD(context, compileData, 0, -1);
          }
        } catch (error) {
          return {
            kind: 'failure',
            failure: mapGenerationError(error, target.getUniqueId(), runtime),
          };
        }

        if (!isCurrent()) return cancelled;
        const invalidTiming = findInvalidTiming(notes);
        if (invalidTiming) {
          return {
            kind: 'failure',
            failure: {
              code: 'generation-failed',
              message: `LiveObject ${target.getUniqueId()} generated ${invalidTiming}`,
              targetId: target.getUniqueId(),
            },
          };
        }

        const groups = new Map<object, string>();
        for (const note of notes) {
          const occurrence = resolveSoundOccurrence(note);
          if (!occurrence) continue;
          if (!privateMachines || !occurrence.machine) {
            return {
              kind: 'failure',
              failure: {
                code: 'generation-failed',
                message: 'This Live Space host cannot bind private Machine voices.',
                targetId: target.getUniqueId(),
              },
            };
          }
          const group = occurrence.groupId ?? note;
          let id = groups.get(group);
          if (id === undefined) {
            id = JSON.stringify([target.getUniqueId(), groups.size]);
            groups.set(group, id);
          }
          try {
            privateMachines.capture(
              {
                id,
                ownerId: (runtime?.getMachineIdentity ?? getPortableSourceId)(occurrence.machine),
                trackId: null,
              },
              occurrence,
              note.getStartTime(),
              note.getSubjectiveDuration(),
            );
          } catch (error) {
            return {
              kind: 'failure',
              failure: mapGenerationError(error, target.getUniqueId(), runtime),
            };
          }
        }
        scaleNotesByTempo(notes, tempoScale);
        merged.merge(notes);
        if (managedError === undefined) {
          for (const note of notes) {
            const occurrence = resolveSoundOccurrence(note);
            const occurrenceId = occurrence && groups.get(occurrence.groupId ?? note);
            const prepared = prepareLiveNote(note, target.getUniqueId(), occurrenceId);
            if (typeof prepared === 'string') {
              managedError = prepared;
              rows.length = 0;
              break;
            }
            rows.push(prepared);
          }
        }
      } finally {
        // Restore the copied object's authored TimeBehavior on the isolated copy.
        soundObject.setTimeBehavior(originalTimeBehavior);
      }
    }
  } finally {
    disposeJavaScriptCompileState(compileData);
  }

  const privateMachinePlan = privateMachines?.finish();
  if (managedError && privateMachinePlan?.occurrences.length)
    return { kind: 'failure', failure: { code: 'generation-failed', message: managedError } };
  const scoreText = merged.toScoreText();
  const noteCount = merged.length;

  if (noteCount === 0) {
    return {
      kind: 'empty',
      empty: {
        targetIds,
        targetCount: targets.length,
        tempo,
        tempoScale,
      },
    };
  }

  return {
    kind: 'prepared',
    batch: {
      targetIds,
      targetCount: targets.length,
      noteCount,
      scoreText,
      rows,
      ...(managedError === undefined ? {} : { managedError }),
      ...(privateMachinePlan?.occurrences.length && { privateMachinePlan }),
      tempoScale,
      tempo,
    },
  };
}

/**
 * Scale every note's start time (p2) and duration (p3) by the tempo factor
 * `60 / tempo`, matching Java Blue Live behavior. Other p-fields are
 * preserved.
 */
export function scaleNotesByTempo(notes: NoteList, tempoScale: number): void {
  for (const note of notes) {
    const startTime = note.getStartTime();
    const duration = note.getObjectiveDuration();
    note.setStartTime(startTime * tempoScale);
    note.setSubjectiveDuration(duration * tempoScale);
  }
}

function findInvalidTiming(notes: NoteList): string | null {
  for (const note of notes) {
    if (!Number.isFinite(note.getStartTime())) {
      return 'a non-finite start time';
    }
    if (!Number.isFinite(note.getObjectiveDuration())) {
      return 'a non-finite duration';
    }
  }
  return null;
}

/**
 * Create a request-local CompileData seeded with the project's arrangement and
 * tables plus any injected runtime sessions. A fresh CompileData per request
 * avoids cross-request state leakage.
 */
function createRequestLocalCompileData(
  project: BlueData,
  runtime?: TriggerRuntimeContext,
): CompileData {
  const compileData = new CompileData(project.getArrangement(), project.getTableSet(), false);
  setExternalMachineExecutor(compileData, runtime?.executeExternalMachine);
  if (runtime?.javaScriptSession) {
    // The data-layer helpers look up the session from the CompileData.
    setJavaScriptSession(compileData, runtime.javaScriptSession);
  }
  if (runtime?.javaRuntimeClient) {
    setJavaRuntimeClient(compileData, runtime.javaRuntimeClient);
  }
  return compileData;
}

function mapGenerationError(
  error: unknown,
  targetId: string,
  runtime?: TriggerRuntimeContext,
): TriggerPreparationFailure {
  const message = error instanceof Error ? error.message : String(error);
  // If the runtime client is absent and the object requires it, the error is
  // an availability issue rather than a generation defect.
  if (!runtime?.javaRuntimeClient && !runtime?.javaScriptSession) {
    if (/runtime|unavailable|not initialized|quickjs/i.test(message)) {
      return {
        code: 'runtime-unavailable',
        message,
        targetId,
      };
    }
  }
  return {
    code: 'generation-failed',
    message,
    targetId,
  };
}

/**
 * Convenience helper exposing the Java-compatible `60 / tempo` tempo scale for
 * diagnostic display and test oracles.
 */
export function computeTempoScale(tempo: number): number {
  return 60 / tempo;
}

// Re-export helpers used by the controller/tests.
export { setScoreStart };
export type { LiveData, LiveObject, SoundObject };
export { TimePosition, TimeDuration };
