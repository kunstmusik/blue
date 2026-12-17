/**
 * Blue Live Manual Trigger controller (main-process owned).
 *
 * Coordinates the single-flight preparation fence for Manual Trigger:
 *   1. Resolve canonical project session ID, document revision, and Blue Live
 *      session generation.
 *   2. Reject early when no project, not running, or another job owns the
 *      single-flight slot.
 *   3. Deep-copy the canonical project (isolated, immutable-for-the-operation).
 *   4. Acquire Java/JavaScript runtime clients through injected accessors.
 *   5. Await the pure preparation service.
 *   6. Re-check both fences (document revision + session generation) before and
 *      immediately before submission.
 *   7. Submit through the captured Project Audio generation.
 *
 * The controller accepts injected accessors so it can be unit-tested without
 * importing main.ts internals or spawning processes.
 */
import { transferProjectEditorIdentities } from '../shared/project-editor/identity';
import { dirname } from 'node:path';
import { createExternalMachineExecutor } from './external-executor';
import type { BlueData } from '@blue/data';
import {
  prepareTriggerBatch,
  type JavaRuntimeClientContract,
  type JavaScriptSession,
  type TriggerRuntimeContext,
} from '@blue/data';
import type {
  LegacyBlueLiveTriggerRequest,
  LegacyBlueLiveTriggerResult,
} from '../shared/project-editor';
import { validateLegacyBlueLiveTriggerRequest } from '../shared/project-editor';
import type { BlueLiveStatusSnapshot } from '../shared/blue-live-status';
import type { ProjectPerformance } from './project-performance';
import { resolveTuningDependencies } from './tuning-scale-dependencies';

export interface BlueLiveJavaRuntimeSession {
  ensureReady(
    data: BlueData,
    projectSessionId: number,
    currentFilePath: string | null,
  ): Promise<JavaRuntimeClientContract>;
}

export interface BlueLiveTriggerEngineSession {
  isRunning(): boolean;
  getStatus(): BlueLiveStatusSnapshot;
  readonly cancellationEpoch?: bigint;
  readonly preparationSignal?: AbortSignal;
  retainInput?: ProjectPerformance['retainInput'];
  machineContext?: ProjectPerformance['machineContext'];
  submitPreparedBatch: ProjectPerformance['submitPreparedBatch'];
}

/**
 * Injected accessors the controller uses to read canonical state. Keeping
 * these as callbacks lets main.ts retain ownership of the module-level state
 * while the controller remains testable.
 */
export interface BlueLiveTriggerControllerAccessors {
  /** Returns the canonical BlueData, or null when no project is loaded. */
  getCanonicalProject(): BlueData | null;
  /** Returns the canonical project session ID. */
  getProjectSessionId(): number;
  /** Returns the canonical document revision. */
  getDocumentRevision(): number;
  /** Returns the active Blue Live engine session, or null. */
  getBlueLiveSession(): BlueLiveTriggerEngineSession | null;
  /** Returns the active JavaScript session, or null. */
  getJavaScriptSession(): JavaScriptSession | null;
  /** Returns the active Java runtime session manager, or null. */
  getJavaRuntimeSessionManager(): BlueLiveJavaRuntimeSession | null;
  /** Returns the current project file path, or null for an unsaved project. */
  getCurrentFilePath(): string | null;
  onRepeatStateChanged?(): void;
}

function validRepeatSettings(tempo: number, beats: number): boolean {
  return (
    Number.isInteger(tempo) &&
    tempo >= 1 &&
    tempo <= 300 &&
    Number.isInteger(beats) &&
    beats >= 1 &&
    beats <= 256
  );
}

const invalidRepeat = { ok: false, message: 'Repeat requires Tempo 1–300 and Repeat 1–256 beats' };

interface ArmedRepeat {
  session: BlueLiveTriggerEngineSession;
  sessionId: number;
  epoch: bigint | undefined;
  release: (() => void) | undefined;
  timer?: ReturnType<typeof setTimeout>;
  settings?: { tempo: number; beats: number };
}

/**
 * Controls single-flight manual-trigger preparation and submission. At most
 * one preparation job may hold the active slot; a competing request returns
 * `busy`.
 */
export class BlueLiveTriggerController {
  private inFlight?: () => boolean;
  private preparing?: AbortController;
  private gateEpoch = 0;
  private acceptingTriggers = true;
  private repeat?: ArmedRepeat;

  constructor(private readonly accessors: BlueLiveTriggerControllerAccessors) {}

  /**
   * Returns true when a preparation job is currently in flight.
   */
  isBusy(): boolean {
    return this.inFlight?.() ?? false;
  }

  closeGate(): void {
    this.gateEpoch++;
    this.acceptingTriggers = false;
    this.preparing?.abort();
    this.stopRepeatSchedule();
  }

  openGate(): void {
    this.acceptingTriggers = true;
  }

  get repeatArmed(): boolean {
    return this.repeat !== undefined && this.repeatIsCurrent(this.repeat);
  }

  /** A powered toggle saves only after the current session can accept it. */
  async changeRepeat(
    armed: boolean,
    commit: (current: () => boolean) => Promise<boolean>,
  ): Promise<{ ok: boolean; message?: string }> {
    const session = this.accessors.getBlueLiveSession();
    const live = this.accessors.getCanonicalProject()?.getLiveData();
    const stale = { ok: false, message: 'Project Audio or the project changed. Try Repeat again.' };
    if (!session?.isRunning() || !live || !this.acceptingTriggers) return stale;
    if (live.isRepeatEnabled() === armed) return this.setRepeatArmed(armed);
    if (armed && !validRepeatSettings(live.getTempo(), live.getRepeat())) return invalidRepeat;

    const gate = this.gateEpoch;
    const sessionId = session.getStatus().sessionId;
    const epoch = session.cancellationEpoch;
    const current = () =>
      this.acceptingTriggers &&
      gate === this.gateEpoch &&
      session === this.accessors.getBlueLiveSession() &&
      session.isRunning() &&
      session.getStatus().sessionId === sessionId &&
      session.cancellationEpoch === epoch;
    // Keep an automatic session alive across the history boundary. A denied
    // edit or a superseding panic must never leave a timer or a retained input.
    let release = armed ? session.retainInput?.() : undefined;
    if (release === null) return { ok: false, message: 'Project Audio is unavailable.' };
    try {
      if (!(await commit(current))) return stale;
      if (!current()) return { ok: true }; // Cancelled after the edit was accepted.
      if (!armed) return this.setRepeatArmed(false);
      const repeat = { session, sessionId, epoch, release };
      release = undefined;
      return this.startRepeat(repeat);
    } finally {
      release?.();
    }
  }

  /** An explicit gesture arms the session. Authoring, load and Redo never do. */
  setRepeatArmed(armed: boolean): { ok: boolean; message?: string } {
    if (!armed) {
      this.stopRepeatSchedule();
      return { ok: true };
    }
    const session = this.accessors.getBlueLiveSession();
    const live = this.accessors.getCanonicalProject()?.getLiveData();
    if (!this.acceptingTriggers || !session?.isRunning() || !live?.isRepeatEnabled())
      return { ok: false, message: 'Enable Project Audio and Repeat to start repeating.' };
    if (this.repeatArmed) return { ok: true };
    const release = session.retainInput?.();
    if (release === null) return { ok: false, message: 'Project Audio is unavailable.' };
    return this.startRepeat({
      session,
      sessionId: session.getStatus().sessionId,
      epoch: session.cancellationEpoch,
      release,
    });
  }

  private startRepeat(repeat: ArmedRepeat) {
    this.stopRepeatSchedule();
    this.repeat = repeat;
    const result = this.syncRepeatSchedule();
    if (result.ok) this.accessors.onRepeatStateChanged?.();
    return result;
  }

  syncRepeatSchedule(): { ok: boolean; message?: string } {
    const repeat = this.repeat;
    if (!repeat) return { ok: true };
    const live = this.accessors.getCanonicalProject()?.getLiveData();
    if (!live?.isRepeatEnabled() || !this.repeatIsCurrent(repeat)) {
      this.stopRepeatSchedule();
      return { ok: true };
    }

    const tempo = live.getTempo();
    const beats = live.getRepeat();
    if (!validRepeatSettings(tempo, beats)) {
      this.stopRepeatSchedule();
      return invalidRepeat;
    }
    const intervalMs = (60_000 * beats) / tempo;
    if (repeat.settings?.tempo !== tempo || repeat.settings.beats !== beats) {
      clearTimeout(repeat.timer);
      repeat.settings = { tempo, beats };
      this.scheduleRepeat(repeat, intervalMs, performance.now() + intervalMs);
    }
    return { ok: true };
  }

  stopRepeatSchedule(): void {
    const repeat = this.repeat;
    if (!repeat) return;
    this.repeat = undefined;
    if (this.inFlight && !this.inFlight()) this.preparing?.abort();
    clearTimeout(repeat.timer);
    repeat.release?.();
    this.accessors.onRepeatStateChanged?.();
  }

  private repeatIsCurrent(repeat: ArmedRepeat): boolean {
    const session = this.accessors.getBlueLiveSession();
    return (
      this.repeat === repeat &&
      this.acceptingTriggers &&
      session === repeat.session &&
      session.isRunning() &&
      session.getStatus().sessionId === repeat.sessionId &&
      session.cancellationEpoch === repeat.epoch
    );
  }

  private scheduleRepeat(repeat: ArmedRepeat, intervalMs: number, deadline: number): void {
    const delay = Math.max(0, Math.ceil(deadline - performance.now()));
    repeat.timer = setTimeout(() => {
      if (!this.repeatIsCurrent(repeat)) {
        if (this.repeat === repeat) this.stopRepeatSchedule();
        return;
      }
      const settings = repeat.settings;
      const result = this.syncRepeatSchedule();
      if (!result.ok) console.warn(`[Blue Live Repeat] ${result.message}`);
      if (this.repeat !== repeat || repeat.settings !== settings) return;
      const elapsed = Math.max(0, Math.floor((performance.now() - deadline) / intervalMs));
      this.scheduleRepeat(repeat, intervalMs, deadline + (elapsed + 1) * intervalMs);
      if (elapsed > 0 || this.isBusy()) return;

      void this.trigger({ mode: 'enabled' }, 1n, () => this.repeatIsCurrent(repeat))
        .then((outcome) => {
          if (!outcome.ok && outcome.status !== 'stale')
            console.warn(`[Blue Live Repeat] ${outcome.message ?? outcome.status}`);
        })
        .catch((error: unknown) => {
          console.warn(`[Blue Live Repeat] ${String(error)}`);
        });
    }, delay);
  }

  /**
   * Handle a trigger request end-to-end. Validates the request, fences by
   * canonical origin, prepares on an isolated copy, re-checks fences, and
   * submits through the engine session.
   */
  async trigger(
    request: LegacyBlueLiveTriggerRequest,
    owner = 1n,
    senderCurrent: () => boolean = () => true,
  ): Promise<LegacyBlueLiveTriggerResult> {
    if (!this.acceptingTriggers) {
      return rejectedResult('not-running', 'Blue Live is unavailable during project replacement');
    }

    const validationCode = validateLegacyBlueLiveTriggerRequest(request);
    if (validationCode) {
      return rejectedResult(validationCode, 'Invalid trigger request');
    }

    if (this.isBusy()) {
      return busyResult();
    }

    const project = this.accessors.getCanonicalProject();
    if (!project) {
      return rejectedResult('no-project', 'No project is loaded');
    }

    const session = this.accessors.getBlueLiveSession();
    if (!session || !session.isRunning()) {
      return rejectedResult('not-running', 'Blue Live is not running');
    }

    const projectSessionId = this.accessors.getProjectSessionId();
    const documentRevision = this.accessors.getDocumentRevision();
    const blueLiveSessionId = session.getStatus().sessionId;

    const release = session.retainInput?.();
    if (release === null) return rejectedResult('not-running', 'Project Audio is unavailable.');
    const epoch = session.cancellationEpoch;
    const gate = this.gateEpoch;
    // A cancelled preparation can still be waiting for an external generator.
    // Only the current owner may block admission or clear the slot on completion.
    const current = () => {
      const active = this.accessors.getBlueLiveSession();
      return (
        this.acceptingTriggers &&
        this.gateEpoch === gate &&
        this.accessors.getProjectSessionId() === projectSessionId &&
        !!active?.isRunning() &&
        active.getStatus().sessionId === blueLiveSessionId &&
        active.cancellationEpoch === epoch &&
        senderCurrent()
      );
    };
    this.preparing?.abort();
    this.inFlight = current;
    const preparing = new AbortController();
    this.preparing = preparing;
    const signal = session.preparationSignal
      ? AbortSignal.any([session.preparationSignal, preparing.signal])
      : preparing.signal;
    try {
      return await this.runPreparation(
        request,
        project,
        projectSessionId,
        documentRevision,
        blueLiveSessionId,
        owner,
        current,
        signal,
      );
    } finally {
      release?.();
      if (this.inFlight === current) {
        this.inFlight = undefined;
        this.preparing = undefined;
      }
    }
  }

  private async runPreparation(
    request: LegacyBlueLiveTriggerRequest,
    project: BlueData,
    projectSessionId: number,
    documentRevision: number,
    blueLiveSessionId: number,
    owner: bigint,
    current: () => boolean,
    signal: AbortSignal,
  ): Promise<LegacyBlueLiveTriggerResult> {
    // Deep-copy the canonical project for isolated preparation.
    const isolatedCopy = project.deepCopy('history') as BlueData;
    const machines = this.accessors.getBlueLiveSession()?.machineContext?.();
    if (machines) transferProjectEditorIdentities(project, isolatedCopy);

    const filename = this.accessors.getCurrentFilePath();
    const preparingCurrent = () =>
      current() && this.accessors.getDocumentRevision() === documentRevision;
    const runtime = this.resolveRuntime(project, projectSessionId, filename, preparingCurrent);
    const result = await prepareTriggerBatch(
      isolatedCopy,
      request.mode,
      'liveObjectId' in request ? request.liveObjectId : undefined,
      {
        ...runtime,
        ...machines,
        executeExternalMachine: createExternalMachineExecutor(
          filename ? dirname(filename) : null,
          signal,
          preparingCurrent,
        ),
      },
    );

    // Fence: check document revision and session generation after preparation.
    const currentRevision = this.accessors.getDocumentRevision();
    const currentSessionId = this.accessors.getProjectSessionId();
    const currentBlueLiveSessionId =
      this.accessors.getBlueLiveSession()?.getStatus().sessionId ?? 0;

    if (currentSessionId !== projectSessionId || currentRevision !== documentRevision) {
      return staleResult('stale-document', currentRevision, currentBlueLiveSessionId);
    }
    if (!current()) {
      return staleResult('stale-session', currentRevision, currentBlueLiveSessionId);
    }
    if (currentBlueLiveSessionId !== blueLiveSessionId) {
      return staleResult('stale-session', currentRevision, currentBlueLiveSessionId);
    }

    if (result.kind === 'failure') {
      if (
        result.failure.code === 'invalid-request' ||
        result.failure.code === 'target-not-found' ||
        result.failure.code === 'invalid-tempo'
      ) {
        return rejectedResult(
          result.failure.code,
          result.failure.message,
          currentRevision,
          currentBlueLiveSessionId,
        );
      }
      return failedResult(
        result.failure.code,
        result.failure.message,
        0,
        0,
        currentRevision,
        currentBlueLiveSessionId,
      );
    }

    if (result.kind === 'empty') {
      return {
        ok: true,
        status: 'empty',
        targetCount: result.empty.targetCount,
        noteCount: 0,
        documentRevision: currentRevision,
        blueLiveSessionId: currentBlueLiveSessionId,
      };
    }

    // Final fence immediately before submission.
    if (!current()) {
      return staleResult('stale-session', currentRevision, currentBlueLiveSessionId);
    }
    const finalSession = this.accessors.getBlueLiveSession();
    if (!finalSession || !finalSession.isRunning()) {
      return rejectedResult('not-running', 'Blue Live stopped before submission');
    }
    const finalRevision = this.accessors.getDocumentRevision();
    const finalSessionId = this.accessors.getProjectSessionId();
    const finalBlueLiveSessionId = finalSession.getStatus().sessionId;
    if (finalSessionId !== projectSessionId || finalRevision !== documentRevision) {
      return staleResult('stale-document', finalRevision, finalBlueLiveSessionId);
    }
    if (finalBlueLiveSessionId !== blueLiveSessionId) {
      return staleResult('stale-session', finalRevision, finalBlueLiveSessionId);
    }

    const submission = await finalSession.submitPreparedBatch(
      result.batch,
      blueLiveSessionId,
      owner,
      () =>
        current() &&
        this.accessors.getDocumentRevision() === documentRevision &&
        this.accessors.getProjectSessionId() === projectSessionId,
    );
    if (
      !current() ||
      this.accessors.getBlueLiveSession()?.getStatus().sessionId !== blueLiveSessionId
    )
      return staleResult('stale-session', finalRevision, blueLiveSessionId);

    if (!submission.ok) {
      return failedResult(
        'engine-rejected',
        submission.message ?? 'Engine rejected the prepared score',
        result.batch.targetCount,
        result.batch.noteCount,
        finalRevision,
        finalBlueLiveSessionId,
      );
    }

    return {
      ok: true,
      status: 'submitted',
      targetCount: result.batch.targetCount,
      noteCount: result.batch.noteCount,
      documentRevision: finalRevision,
      blueLiveSessionId: finalBlueLiveSessionId,
    };
  }

  private resolveRuntime(
    project: BlueData,
    projectSessionId: number,
    filePath: string | null,
    isCurrent: () => boolean,
  ): TriggerRuntimeContext {
    return {
      isCurrent,
      javaScriptSession: this.accessors.getJavaScriptSession() ?? undefined,
      ensureJavaRuntime: async () => {
        if (!isCurrent()) return undefined;
        const manager = this.accessors.getJavaRuntimeSessionManager();
        return manager?.ensureReady(project, projectSessionId, filePath);
      },
      resolveTuningDependencies: (soundObject) =>
        resolveTuningDependencies(soundObject, { scope: 'performance' }),
    };
  }
}

/**
 * Close the trigger admission gate and await complete engine cancellation
 * before a caller installs a replacement canonical project.
 */
export async function stopBlueLiveForProjectReplacement(
  controller: BlueLiveTriggerController,
  session: { stop(): Promise<unknown> } | null,
): Promise<void> {
  controller.closeGate();
  if (session) {
    await session.stop();
  }
}

// ─── Result constructors ───

function busyResult(): LegacyBlueLiveTriggerResult {
  return {
    ok: false,
    status: 'busy',
    code: undefined,
    message: 'A trigger is already in progress',
    targetCount: 0,
    noteCount: 0,
    documentRevision: 0,
    blueLiveSessionId: 0,
  };
}

function rejectedResult(
  code: LegacyBlueLiveTriggerResult['code'],
  message: string,
  documentRevision = 0,
  blueLiveSessionId = 0,
): LegacyBlueLiveTriggerResult {
  return {
    ok: false,
    status: 'rejected',
    code,
    message,
    targetCount: 0,
    noteCount: 0,
    documentRevision,
    blueLiveSessionId,
  };
}

function failedResult(
  code: LegacyBlueLiveTriggerResult['code'],
  message: string,
  targetCount: number,
  noteCount: number,
  documentRevision: number,
  blueLiveSessionId: number,
): LegacyBlueLiveTriggerResult {
  return {
    ok: false,
    status: 'failed',
    code,
    message,
    targetCount,
    noteCount,
    documentRevision,
    blueLiveSessionId,
  };
}

function staleResult(
  code: 'stale-document' | 'stale-session',
  documentRevision: number,
  blueLiveSessionId: number,
): LegacyBlueLiveTriggerResult {
  return {
    ok: false,
    status: 'stale',
    code,
    message:
      code === 'stale-document'
        ? 'The project changed before the trigger could complete'
        : 'The Blue Live session changed before the trigger could complete',
    targetCount: 0,
    noteCount: 0,
    documentRevision,
    blueLiveSessionId,
  };
}
