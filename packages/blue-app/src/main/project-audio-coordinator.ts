import type {
  RuntimeScoreSharedControl,
  RuntimeScoreSharedResult,
  RuntimeScoreSharedSnapshot,
} from '@blue/engine-client';
import type { ProjectAudioLifetime } from '../shared/program-settings';

export interface ProjectAudioFence {
  documentId: string;
  generation: bigint;
}

export interface ProjectAudioHost {
  /** The Csound Score performer must be recompiled after a terminal run. */
  readonly singleRun?: boolean;
  read(): Promise<RuntimeScoreSharedSnapshot>;
  control(command: RuntimeScoreSharedControl): Promise<RuntimeScoreSharedResult>;
  /** Resolves after releasing the device. A failed release can be retried. */
  dispose(): Promise<void>;
}

type DeviceRelease = Pick<ProjectAudioHost, 'dispose'>;

/** The device opened, but startup failed before the host could be handed off. */
export class ProjectAudioRollbackError extends Error {
  constructor(
    readonly release: DeviceRelease,
    cause: unknown,
  ) {
    super(errorMessage(cause), { cause });
  }
}

export interface ProjectAudioCoordinatorDeps {
  start(
    activation: ProjectAudioFence & { lifetime: ProjectAudioLifetime; signal: AbortSignal },
  ): Promise<ProjectAudioHost | null>;
}

export interface ProjectAudioSnapshot {
  documentId: string | null;
  generation: bigint;
  sequence: bigint;
  desiredLifetime: ProjectAudioLifetime;
  effectiveLifetime: ProjectAudioLifetime;
  enabled: boolean;
  powerHeld: boolean;
  inputUses: number;
  readiness: 'idle' | 'preparing' | 'ready' | 'failed';
  native: RuntimeScoreSharedSnapshot | null;
  diagnostic: string | null;
}

export type ProjectAudioControlOutcome =
  | { status: 'processed'; result: RuntimeScoreSharedResult }
  | { status: 'stale' | 'unavailable'; reason: string };

interface Preparation {
  finished: Promise<void>;
  ready: Promise<void>;
  explicitUse: boolean;
  projectUse: boolean;
}

function inUse(native: RuntimeScoreSharedSnapshot | null): boolean {
  return (
    !!native &&
    ((native.transport !== 'stopped' && native.transport !== 'completed') ||
      native.tracks.some((track) => track.pending !== undefined))
  );
}

function stale(reason: string): ProjectAudioControlOutcome {
  return { status: 'stale', reason };
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function hostFaultMessage(frame?: bigint): string {
  const position = frame === undefined ? '' : ` at frame ${frame}`;
  return `Shared project audio failed${position}. Correct the playback error, then choose Audio On or Play to retry.`;
}

/**
 * Main owns the device generation and desired/effective lifetime. The host owns
 * musical runs and revisions. An idle project can prepare one parked host.
 * Stop keeps the parked host under Always On and releases the last cold use.
 * Selecting Render on Play retires quiet warm preparation unless Play or Launch
 * has claimed it. Off, output/project replacement and terminal failures fence
 * ownership immediately and gate the next start on cleanup, including late hosts.
 */
export class ProjectAudioCoordinator {
  private documentId: string | null = null;
  private generation = 0n;
  private sequence = 0n;
  private desiredLifetime: ProjectAudioLifetime = 'renderOnPlay';
  private effectiveLifetime: ProjectAudioLifetime = 'renderOnPlay';
  private enabled = false;
  private powerHeld = false;
  private inputUses = 0;
  private diagnostic: string | null = null;
  private host: ProjectAudioHost | null = null;
  private native: RuntimeScoreSharedSnapshot | null = null;
  private controller: AbortController | null = null;
  private preparation: Preparation | null = null;
  private retirement = Promise.resolve();
  private failedRelease?: DeviceRelease | 'retrying';
  private controls = Promise.resolve();
  private listeners = new Set<(snapshot: ProjectAudioSnapshot) => void>();

  constructor(private readonly deps: ProjectAudioCoordinatorDeps) {}

  /** A standalone Clips fallback must not bypass a failed shared device close. */
  get hasFailedRelease(): boolean {
    return this.failedRelease !== undefined;
  }

  snapshot(): ProjectAudioSnapshot {
    return {
      documentId: this.documentId,
      generation: this.generation,
      sequence: this.sequence,
      desiredLifetime: this.desiredLifetime,
      effectiveLifetime: this.effectiveLifetime,
      enabled: this.enabled,
      powerHeld: this.powerHeld,
      inputUses: this.inputUses,
      readiness: this.host
        ? 'ready'
        : this.preparation
          ? 'preparing'
          : this.diagnostic
            ? 'failed'
            : 'idle',
      native: this.native,
      diagnostic: this.diagnostic,
    };
  }

  subscribe(listener: (snapshot: ProjectAudioSnapshot) => void): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  setProject(documentId: string | null, lifetime: ProjectAudioLifetime, enable = true): void {
    if (this.documentId === documentId) {
      if (documentId !== null) this.setDesiredLifetime(documentId, lifetime);
      return;
    }
    this.retire();
    this.documentId = documentId;
    this.enabled = documentId !== null && enable;
    this.desiredLifetime = lifetime;
    this.effectiveLifetime = lifetime;
    this.publish();
    this.prepareWarm();
  }

  setDesiredLifetime(documentId: string, lifetime: ProjectAudioLifetime): void {
    if (this.documentId !== documentId || this.desiredLifetime === lifetime) return;
    this.desiredLifetime = lifetime;
    if (
      lifetime === 'renderOnPlay' &&
      this.preparation &&
      !this.powerHeld &&
      !this.preparation.explicitUse
    ) {
      this.retire();
    } else if (!inUse(this.native) && !this.preparation) {
      this.applyStoppedLifetime(false);
    }
    this.publish();
    this.prepareWarm();
  }

  /** Explicit Power holds the device independently of the transport lifetime. */
  async powerOn(fence: ProjectAudioFence): Promise<ProjectAudioSnapshot | null> {
    if (!this.matches(fence)) return null;
    this.powerHeld = true;
    this.publish();
    return this.acquire(fence);
  }

  /** A lease spans preparation, admission and the last release tail. */
  retainInput(fence: ProjectAudioFence): (() => void) | null {
    if (!this.matches(fence) || !this.host) return null;
    this.inputUses++;
    let released = false;
    return () => {
      if (released || !this.matches(fence)) return;
      released = true;
      if (--this.inputUses === 0) void this.releaseIfIdle(fence);
    };
  }

  private get retained(): boolean {
    return this.powerHeld || this.inputUses > 0;
  }

  async audioOn(fence: ProjectAudioFence): Promise<ProjectAudioSnapshot | null> {
    if (!this.matches(fence)) return null;
    this.enableAudio();
    if (this.effectiveLifetime === 'alwaysOn') {
      await this.prepare(fence);
    } else if (this.diagnostic) {
      const previousFailure = this.diagnostic;
      const deviceReleased = await this.retirement.then(
        () => true,
        () => false,
      );
      if (deviceReleased && this.matches(fence) && this.diagnostic === previousFailure) {
        this.diagnostic = null;
        this.publish();
      }
    }
    return this.matches(fence) ? this.snapshot() : null;
  }

  async audioOff(fence: ProjectAudioFence): Promise<boolean> {
    if (!this.matches(fence)) return false;
    this.enabled = false;
    this.retire();
    this.publish();
    return this.retirement.then(
      () => true,
      () => false,
    );
  }

  /** Fences a confirmed output change and reports whether the old device was released. */
  async replaceOutput(fence: ProjectAudioFence): Promise<boolean> {
    if (!this.matches(fence)) return false;
    const held = this.powerHeld;
    this.retire();
    this.powerHeld = held;
    const released = this.retirement.then(
      () => true,
      () => false,
    );
    this.publish();
    this.prepareWarm();
    return released;
  }

  /** Explicit Play or Launch may rearm audio and share an in-flight preparation. */
  async acquire(
    fence: ProjectAudioFence,
    use: 'project' | 'audition' = 'project',
  ): Promise<ProjectAudioSnapshot | null> {
    if (!this.matches(fence)) return null;
    this.enableAudio();
    await this.prepare(fence, use);
    return this.matches(fence) ? this.snapshot() : null;
  }

  /** A joined request or retained lifetime still needs a host if a cold audition is cancelled. */
  wantsProjectHost(fence: ProjectAudioFence): boolean {
    return (
      this.matches(fence) &&
      (this.powerHeld || this.desiredLifetime === 'alwaysOn' || !!this.preparation?.projectUse)
    );
  }

  control(
    fence: ProjectAudioFence,
    command: RuntimeScoreSharedControl,
  ): Promise<ProjectAudioControlOutcome> {
    return this.enqueue(async () => {
      if (!this.matches(fence)) return stale('Project audio generation changed.');
      const host = this.host;
      if (!host) return { status: 'unavailable', reason: 'Project audio is not ready.' };
      try {
        const before = await host.read();
        if (!this.owns(fence, host)) return stale('Project audio generation changed.');
        this.validateNative(before);
        // Native validates the complete payload when a retained command is retried.
        const retained = before.results.some((result) => result.identity === command.commandId);
        if (
          command.owner.sessionId !== before.owner.sessionId ||
          command.owner.generation !== before.owner.generation ||
          (!retained &&
            (command.runToken !== before.runToken ||
              command.requiredAppliedRevision !== before.appliedRevision))
        ) {
          this.publishNative(before);
          return stale('The engine owner, musical run or applied revision changed.');
        }
        const result = await host.control(command);
        if (!this.owns(fence, host)) return stale('Project audio generation changed.');
        if (result.reason === 'host-fault') {
          this.fault(fence, hostFaultMessage(result.effective?.frame));
          return { status: 'processed', result };
        }
        const after = await host.read();
        if (!this.owns(fence, host)) return stale('Project audio generation changed.');
        this.validateNative(after);
        const settled =
          (command.kind === 'stop' && result.code === 'applied') ||
          ['cancelled', 'missed', 'rejected', 'stale', 'expired', 'unavailable'].includes(
            result.code,
          );
        this.publishNative(after, settled);
        return { status: 'processed', result };
      } catch (error) {
        if (!this.owns(fence, host)) return stale('Project audio generation changed.');
        const reason = errorMessage(error);
        this.fault(fence, reason);
        return { status: 'unavailable', reason };
      }
    });
  }

  /** Stop cancels pre-device preparation or forwards a captured native Stop. */
  stop(
    fence: ProjectAudioFence,
    command?: RuntimeScoreSharedControl & { kind: 'stop' },
  ): Promise<ProjectAudioControlOutcome | null> {
    if (!this.matches(fence)) return Promise.resolve(stale('Project audio generation changed.'));
    if (this.preparation) {
      if (this.powerHeld) return Promise.resolve(null);
      this.retire();
      this.publish();
      return Promise.resolve(null);
    }
    if (this.host && command) return this.control(fence, command);
    return this.releaseIfIdle(fence);
  }

  /** Failed requests can release their parked cold host without stopping another use. */
  releaseIfIdle(
    fence: ProjectAudioFence,
    canRelease: () => boolean = () => true,
  ): Promise<ProjectAudioControlOutcome | null> {
    return this.enqueue(async () => {
      if (!this.matches(fence)) return stale('Project audio generation changed.');
      if (this.host && inUse(this.native)) {
        return { status: 'unavailable', reason: 'A current native Stop is required.' };
      }
      if (
        this.host &&
        !this.retained &&
        this.effectiveLifetime === 'renderOnPlay' &&
        canRelease()
      ) {
        this.retire();
        this.publish();
      }
      return null;
    });
  }

  replaceCompletedHost(fence: ProjectAudioFence, prepare: boolean): Promise<boolean> {
    return this.enqueue(async () => {
      if (!this.matches(fence) || !this.host?.singleRun || inUse(this.native)) return false;
      this.retire();
      this.publish();
      if (prepare) this.prepareWarm();
      return true;
    });
  }

  /** Refreshes authoritative runtime state, including a natural completed run. */
  refresh(fence: ProjectAudioFence): Promise<ProjectAudioSnapshot | null> {
    return this.enqueue(async () => {
      if (!this.matches(fence)) return null;
      const host = this.host;
      if (!host) return this.snapshot();
      try {
        const next = await host.read();
        if (!this.owns(fence, host)) return null;
        this.validateNative(next);
        this.publishNative(next);
      } catch (error) {
        if (!this.owns(fence, host)) return null;
        this.fault(fence, errorMessage(error));
      }
      return this.snapshot();
    });
  }

  fault(fence: ProjectAudioFence, reason: string): void {
    if (!this.matches(fence)) return;
    this.retire(reason);
    this.publish();
  }

  private matches(fence: ProjectAudioFence): boolean {
    return this.documentId === fence.documentId && this.generation === fence.generation;
  }

  private owns(fence: ProjectAudioFence, host: ProjectAudioHost): boolean {
    return this.matches(fence) && this.host === host;
  }

  private publish(): void {
    this.sequence++;
    const snapshot = this.snapshot();
    for (const listener of this.listeners) {
      try {
        listener(snapshot);
      } catch (error) {
        console.warn('Unable to publish a project audio update.', error);
      }
    }
  }

  private enableAudio(): void {
    if (this.enabled) return;
    this.enabled = true;
    this.publish();
  }

  private prepareWarm(): void {
    if (
      this.documentId !== null &&
      this.enabled &&
      !this.diagnostic &&
      (this.powerHeld || this.effectiveLifetime === 'alwaysOn')
    ) {
      void this.prepare({ documentId: this.documentId, generation: this.generation });
    }
  }

  private prepare(
    fence: ProjectAudioFence,
    use: 'quiet' | 'project' | 'audition' = 'quiet',
  ): Promise<void> {
    if (!this.matches(fence)) return Promise.resolve();
    if (this.host) return Promise.resolve();
    if (this.preparation) {
      this.preparation.explicitUse ||= use !== 'quiet';
      this.preparation.projectUse ||= use === 'project';
      return this.preparation.ready;
    }
    const controller = new AbortController();
    const lifetime = this.effectiveLifetime;
    if (use !== 'quiet') this.retryFailedRelease();
    const finished = this.retirement.then(() => this.start(fence, lifetime, controller.signal));
    const ready = finished.catch((error: unknown) => {
      if (!this.matches(fence)) return;
      this.retirement = finished;
      this.failPreparation(fence, error);
    });
    this.controller = controller;
    this.preparation = {
      finished,
      ready,
      explicitUse: use !== 'quiet',
      projectUse: use === 'project',
    };
    this.diagnostic = null;
    this.publish();
    return ready;
  }

  private async start(
    fence: ProjectAudioFence,
    lifetime: ProjectAudioLifetime,
    signal: AbortSignal,
  ): Promise<void> {
    if (signal.aborted) return;
    let host: ProjectAudioHost | undefined;
    let adopted = false;
    let failure: { error: unknown } | undefined;
    try {
      const activation = { ...fence, lifetime, signal };
      host = (await this.deps.start(activation)) ?? undefined;
      if (!host && !signal.aborted && this.wantsProjectHost(fence))
        host = (await this.deps.start(activation)) ?? undefined;
      if (signal.aborted) return;
      if (!host) {
        this.preparation = null;
        this.controller = null;
        this.effectiveLifetime = this.desiredLifetime;
        this.publish();
        return;
      }
      const native = await host.read();
      if (signal.aborted) return;
      this.validateNative(native);
      if (inUse(native)) throw new Error('Project audio host did not start parked.');
      this.preparation = null;
      this.host = host;
      this.native = native;
      this.effectiveLifetime = this.desiredLifetime;
      adopted = true;
      this.publish();
    } catch (error) {
      if (error instanceof ProjectAudioRollbackError) {
        // Reject preparation.finished even if Off or a project switch has already
        // fenced this attempt. Its retirement must wait for the same device.
        this.failedRelease = error.release;
        throw error;
      }
      failure = { error };
    } finally {
      if (!adopted && host) await this.releaseHost(host);
    }
    if (failure) this.failPreparation(fence, failure.error);
  }

  private failPreparation(fence: ProjectAudioFence, error: unknown): void {
    if (!this.matches(fence)) return;
    const controller = this.controller;
    this.controller = null;
    this.preparation = null;
    this.powerHeld = false;
    this.diagnostic = errorMessage(error);
    this.effectiveLifetime = this.desiredLifetime;
    controller?.abort();
    this.publish();
  }

  private validateNative(native: RuntimeScoreSharedSnapshot): void {
    const previous = this.native;
    if (
      previous &&
      (native.owner.sessionId !== previous.owner.sessionId ||
        native.owner.generation !== previous.owner.generation)
    ) {
      throw new Error('Project audio host changed ownership.');
    }
    if (native.readiness === 'host-fault') throw new Error(hostFaultMessage(native.frame));
    if (native.readiness !== 'ready') {
      throw new Error(`Shared project audio is unavailable (${native.readiness}).`);
    }
    // Older hosts can return ready even after a rejected performance block.
    const fault =
      native.records.find(({ result }) => result.reason === 'host-fault')?.result ??
      native.results.find(({ reason }) => reason === 'host-fault');
    if (fault) throw new Error(hostFaultMessage(fault.effective?.frame));
  }

  private publishNative(next: RuntimeScoreSharedSnapshot, settled = false): void {
    const previous = this.native;
    this.native = next;
    if (!inUse(next) && !this.host?.singleRun)
      this.applyStoppedLifetime(settled || inUse(previous));
    this.publish();
  }

  private applyStoppedLifetime(releaseCold: boolean): void {
    const changed = this.effectiveLifetime !== this.desiredLifetime;
    this.effectiveLifetime = this.desiredLifetime;
    if (
      this.host &&
      !this.retained &&
      this.effectiveLifetime === 'renderOnPlay' &&
      (releaseCold || changed)
    ) {
      this.retire();
    }
  }

  private async releaseHost(host: DeviceRelease): Promise<void> {
    try {
      await host.dispose();
      this.failedRelease = undefined;
    } catch (error) {
      this.failedRelease = host;
      throw error;
    }
  }

  // A failed close blocks automatic warmup. A later explicit start or generation
  // change can retry that close, but may only open a device after it succeeds.
  private retryFailedRelease(): void {
    const host = this.failedRelease;
    if (!host || host === 'retrying' || this.preparation) return;
    this.failedRelease = 'retrying';
    this.retirement = this.retirement.catch(() => this.releaseHost(host));
  }

  private retire(reason: string | null = null): void {
    this.retryFailedRelease();
    const preparation = this.preparation;
    const host = this.host;
    const controller = this.controller;
    const retirementGeneration = ++this.generation;
    this.controller = null;
    this.preparation = null;
    this.powerHeld = false;
    this.inputUses = 0;
    this.host = null;
    this.native = null;
    this.diagnostic = reason;
    this.effectiveLifetime = this.desiredLifetime;
    this.controls = Promise.resolve();
    const closing = host ? Promise.resolve().then(() => this.releaseHost(host)) : undefined;
    this.retirement = Promise.all([this.retirement, preparation?.finished, closing]).then(() => {});
    void this.retirement.catch((error: unknown) => {
      if (this.generation !== retirementGeneration || this.preparation) return;
      this.diagnostic = reason
        ? `${reason} Device release also failed. ${errorMessage(error)}`
        : errorMessage(error);
      this.publish();
    });
    controller?.abort();
  }

  private enqueue<T>(operation: () => Promise<T>): Promise<T> {
    const result = this.controls.then(operation);
    this.controls = result.then(
      () => undefined,
      () => undefined,
    );
    return result;
  }
}
