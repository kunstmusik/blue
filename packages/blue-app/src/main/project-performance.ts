import { bindPrivateMachines } from './shared-machine-reconciliation';
import type {
  TriggerRuntimeContext,
  SharedMachinePlan,
  CompiledMidiInstrumentTarget,
  PreparedLiveNote,
  PreparedScoreBatch,
} from '@blue/data';
import {
  SharedTransactionTransportError,
  type EngineClient,
  type ProjectInputBatch,
  type SharedMachineResources,
  type ProjectInputRow,
  type ProjectPerformanceReceipt,
  type RuntimeScoreOwner,
} from '@blue/engine-client';
import type { BlueLiveStatusSnapshot } from '../shared/blue-live-status';
import type {
  ProjectInputOutcome,
  EvaluateCodeRequest,
  EvaluateCodeResult,
} from '../shared/project-performance';

export interface ProjectInputTransport {
  readonly owner: RuntimeScoreOwner;
  readonly isCurrent: () => boolean;
  readonly client: Pick<
    EngineClient,
    'projectInputBatch' | 'projectInputRelease' | 'projectInputPanic' | 'readProjectInputReceipts'
  >;
}
interface PerformanceHost {
  machineContext?: () => TriggerRuntimeContext;
  publishPrivate?: (
    input: ProjectInputBatch,
    machines: SharedMachineResources,
    current: () => boolean,
  ) => Promise<{ ok: true } | { ok: false; message: string }>;
  transport: ProjectInputTransport;
  generation: number;
  targets: () => readonly CompiledMidiInstrumentTarget[];
  snapshot: () => { sampleRate: number; appliedRevision: bigint } | null;
  retain: () => null | (() => void);
  fault: (message: string) => void;
  diagnostic: (message: string) => void;
}

const stale = { ok: false, message: 'Project audio changed or the input was cancelled.' };
type Voice = { request: bigint; owner: bigint; finish: () => void };

/** One instance belongs to one installed graph. Never reacquire a client on completion. */
export class ProjectPerformance {
  private next = 1n;
  // Never reuse window or preview IDs across replacement graphs. Repeat uses 1.
  private static nextOwner = 2n;
  private epoch = 1n;
  private disposed = false;
  private reading = false;
  private voices = new Map<bigint, Voice>();
  private readonly retiredBatchReleases = new Set<bigint>();
  constructor(private readonly host: PerformanceHost) {}
  private identity() {
    const { sessionId, generation } = this.host.transport.owner;
    return { session: sessionId, generation, request: this.next++ };
  }
  isRunning = () => !this.disposed && this.host.transport.isCurrent() && !!this.host.snapshot();
  getStatus(): BlueLiveStatusSnapshot {
    const running = this.isRunning();
    return { running, status: running ? 'running' : 'stopped', sessionId: this.host.generation };
  }
  get targets() {
    // The compiler preserves Java assignment labels, including numeric text and aliases.
    return this.host.targets().flatMap((t) =>
      String(t.runtimeInstrumentId)
        .split(',')
        .map((label) => {
          const id = label.trim().replace(/^\+/, '');
          return { ...t, runtimeInstrumentId: /^[1-9]\d*$/.test(id) ? Number(id) : id };
        }),
    );
  }
  private preparation = new AbortController();
  get preparationSignal() {
    return this.preparation.signal;
  }
  get cancellationEpoch() {
    return this.epoch;
  }
  retainInput() {
    return this.isRunning() ? this.host.retain() : null;
  }
  get active() {
    return this.voices.size > 0;
  }
  machineContext() {
    return this.host.machineContext?.();
  }
  async submitPreparedBatch(
    batch: PreparedScoreBatch,
    expected: number,
    owner: bigint,
    current: () => boolean,
  ) {
    if (expected !== this.host.generation || !current()) return stale;
    if (batch.managedError || batch.rows.length !== batch.noteCount)
      return { ok: false, message: batch.managedError ?? 'Incomplete Live note batch.' };
    return this.submit(batch.rows, owner, current, undefined, batch.privateMachinePlan);
  }
  async submit(
    notes: readonly PreparedLiveNote[],
    owner: bigint,
    current: () => boolean = () => true,
    token?: bigint,
    plan?: SharedMachinePlan,
  ): Promise<ProjectInputOutcome> {
    const snapshot = this.host.snapshot();
    if (!snapshot || !this.isRunning() || !current()) return stale;
    if (!notes.length) return { ok: true };
    if (token !== undefined && (notes.length !== 1 || this.voices.has(token)))
      return { ok: false, message: 'Invalid activation token.' };
    let machines: SharedMachineResources | undefined;
    try {
      machines = bindPrivateMachines([
        {
          instance: 0n,
          events: notes.map((_, index) => ({ key: BigInt(index + 1) })),
          targets: notes.map((note) => note.target),
          plan,
        },
      ]);
    } catch (error) {
      return { ok: false, message: String(error) };
    }
    if (machines && !this.host.publishPrivate)
      return { ok: false, message: 'This engine cannot bind private Live Machine notes.' };
    const targets = new Set(this.targets.map((t) => t.runtimeInstrumentId));
    const rows: ProjectInputRow[] = [];
    for (const note of notes) {
      const instrument = note.instrument;
      const target = typeof instrument === 'number' ? Math.trunc(instrument) : instrument;
      if (note.target?.kind !== 'self' && !targets.has(target))
        return {
          ok: false,
          message: `Live cell ${note.liveObjectId} needs instrument ${instrument}, which is unavailable in Project Audio.`,
        };
      const frames = Math.round(snapshot.sampleRate * note.startSeconds);
      if (!Number.isSafeInteger(frames) || frames < 0)
        return { ok: false, message: 'Live note onset is outside the audio clock.' };
      rows.push({
        token: token ?? this.next++,
        onsetFrames: BigInt(frames),
        duration: note.durationSeconds,
        pfields: note.pfields,
        ...(typeof instrument === 'number'
          ? { instrument, target: Math.trunc(instrument) }
          : { instrument }),
      });
    }
    const release = this.retainInput();
    if (!release) return stale;
    const epoch = this.epoch;
    const identity = this.identity();
    let remaining = rows.length;
    const finish = () => {
      if (--remaining === 0) release();
    };
    for (const row of rows)
      this.voices.set(row.token, { owner, request: identity.request, finish });
    const canSend = () => this.isRunning() && epoch === this.epoch && current();
    const reject = () => {
      for (const row of rows) this.retire(row.token, identity.request);
    };
    try {
      if (machines) {
        const sent = await this.host.publishPrivate!(
          { identity, owner, epoch, revision: snapshot.appliedRevision, rows },
          machines,
          canSend,
        );
        if (!sent.ok) {
          reject();
          return sent;
        }
        return canSend() ? { ok: true } : stale;
      }
      const result = await this.host.transport.client.projectInputBatch(
        { identity, owner, epoch, revision: snapshot.appliedRevision, rows },
        canSend,
      );
      if (!result.ok || result.receipt.disposition !== 'admitted') {
        reject();
        if (!result.ok && result.uncertain && this.isRunning()) this.host.fault(result.message);
        return { ok: false, message: result.ok ? result.receipt.diagnostic : result.message };
      }
      if (!this.isRunning() || epoch !== this.epoch) return stale;
      return { ok: true };
    } catch (error) {
      reject();
      if (
        this.isRunning() &&
        !(error instanceof SharedTransactionTransportError && !error.unreliableReply)
      )
        this.host.fault(String(error));
      return { ok: false, message: String(error) };
    }
  }
  allocateOwner() {
    return ProjectPerformance.nextOwner++;
  }
  allocateToken() {
    return this.next++;
  }
  async release(owner: bigint, token?: bigint): Promise<ProjectInputOutcome> {
    if (!this.isRunning() || (token !== undefined && this.voices.get(token)?.owner !== owner))
      return { ok: true };
    return this.cancel(owner, token);
  }
  /** End a batch whose unique owner will never submit any new voices. */
  async releaseRetiredBatch(owner: bigint): Promise<ProjectInputOutcome> {
    const result = await this.release(owner);
    if (!result.ok && this.isRunning()) this.retiredBatchReleases.add(owner);
    return result;
  }

  panic() {
    this.epoch++;
    const previous = this.preparation;
    this.preparation = new AbortController();
    previous.abort();
    return this.cancel();
  }
  private async cancel(owner?: bigint, token?: bigint): Promise<ProjectInputOutcome> {
    if (!this.isRunning()) return stale;
    const identity = this.identity();
    const { client } = this.host.transport;
    try {
      const result =
        owner === undefined
          ? await client.projectInputPanic(identity, this.isRunning)
          : await client.projectInputRelease({ identity, owner, token }, this.isRunning);
      if (!this.isRunning()) return stale;
      if (!result.ok || result.receipt.disposition === 'rejected') {
        const message = result.ok ? result.receipt.diagnostic : result.message;
        if (!result.ok && result.uncertain) this.host.fault(message);
        return { ok: false, message };
      }
      return { ok: true };
    } catch (error) {
      if (this.isRunning()) this.host.fault(String(error));
      return { ok: false, message: String(error) };
    }
  }
  private retire(token: bigint, request: bigint) {
    const voice = this.voices.get(token);
    if (!voice || voice.request !== request) return;
    this.voices.delete(token);
    voice.finish();
  }
  private observe(r: ProjectPerformanceReceipt) {
    if (r.token === undefined || this.voices.get(r.token)?.request !== r.identity.request) return;
    if (r.disposition === 'runtime-failure') this.host.diagnostic(r.diagnostic);
    if (['finished', 'cancelled', 'runtime-failure', 'rejected'].includes(r.disposition))
      this.retire(r.token, r.identity.request);
  }
  async poll() {
    if (this.reading || !this.isRunning()) return;
    if (!this.active) {
      this.retiredBatchReleases.clear();
      return;
    }
    this.reading = true;
    try {
      const result = await this.host.transport.client.readProjectInputReceipts(
        this.identity(),
        this.isRunning,
      );
      if (!this.isRunning()) return;
      if (!result.ok) {
        this.host.fault(result.message);
        return;
      }
      for (const receipt of result.receipts) {
        // A read rejection applies to the stream. No terminal voice receipts can follow.
        if (receipt.token === undefined && receipt.disposition === 'rejected') {
          this.host.fault(receipt.diagnostic || 'Project Audio input is no longer available.');
          return;
        }
        this.observe(receipt);
      }
      // A failed terminal release still belongs to this installed graph. Try
      // one exact owner per poll and give any other retiring batches a turn.
      for (const owner of this.retiredBatchReleases) {
        this.retiredBatchReleases.delete(owner);
        if (Array.from(this.voices.values()).some((voice) => voice.owner === owner)) {
          await this.releaseRetiredBatch(owner);
          break;
        }
      }
    } catch (error) {
      if (this.isRunning()) this.host.fault(String(error));
    } finally {
      this.reading = false;
    }
  }
  dispose() {
    this.disposed = true;
    this.preparation.abort();
    for (const voice of this.voices.values()) voice.finish();
    this.voices.clear();
    this.retiredBatchReleases.clear();
  }
}

/** A channel for explicit editor commands. Independent of managed notes and Apply. */
export function projectEvaluator(
  client: Pick<EngineClient, 'projectEvaluate'>,
  owner: RuntimeScoreOwner,
  isCurrent: () => boolean,
) {
  let next = 1n;
  return async (
    request: EvaluateCodeRequest,
    isEditorCurrent: () => boolean = () => true,
  ): Promise<EvaluateCodeResult> => {
    const unknown: EvaluateCodeResult = {
      ok: false,
      routedTo: 'shared',
      disposition: 'unknown',
      message: 'The connection changed. Csound may have received the code.',
    };
    try {
      const result = await client.projectEvaluate(
        {
          identity: { session: owner.sessionId, generation: owner.generation, request: next++ },
          language: request.editorKind === 'orc' ? 'orchestra' : 'score',
          text: request.text,
        },
        () => isCurrent() && isEditorCurrent(),
      );
      if (!result.ok)
        return result.uncertain
          ? unknown
          : { ok: false, routedTo: 'none', disposition: 'rejected', message: result.message };
      const { disposition, diagnostic } = result.receipt;
      if (disposition === 'submitted' || disposition === 'evaluated')
        return { ok: true, routedTo: 'shared', disposition };
      return {
        ok: false,
        routedTo: 'shared',
        disposition: disposition === 'runtime-failure' ? disposition : 'rejected',
        message: diagnostic || 'Csound did not accept the code.',
      };
    } catch {
      return unknown;
    }
  };
}

/** Evaluate on a captured ordinary playback client using the legacy command wire format. */
export async function evaluateOrdinaryProject(
  client: Pick<EngineClient, 'evaluateRealtime'>,
  request: EvaluateCodeRequest,
  isCurrent: () => boolean,
): Promise<EvaluateCodeResult> {
  const orchestra = request.editorKind === 'orc';
  const reply = await client.evaluateRealtime(
    orchestra ? 'orchestra' : 'score',
    request.text,
    isCurrent,
  );
  switch (reply.kind) {
    case 'accepted':
      return { ok: true, routedTo: 'realtime', disposition: orchestra ? 'evaluated' : 'submitted' };
    case 'failed':
      return {
        ok: false,
        routedTo: 'realtime',
        disposition: 'runtime-failure',
        message: reply.message || 'Csound did not accept the code.',
      };
    case 'rejected':
      return { ok: false, routedTo: 'none', disposition: 'rejected', message: reply.message };
    case 'uncertain':
      return {
        ok: false,
        routedTo: 'realtime',
        disposition: 'unknown',
        message: 'The connection changed. Csound may have received the code.',
      };
  }
}
