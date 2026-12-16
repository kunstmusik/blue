import { setTimeout as delay } from 'node:timers/promises';
import {
  SharedTransactionTransportError,
  type ProjectInputBatch,
  type RuntimeScoreOwner,
  type SharedStage,
  type SharedDecision,
  type SharedReceipt,
  type SharedTransactionFence,
  type SharedTransactionSnapshot,
  type SharedMachineResources,
  type SharedMachineControlValue,
  type RuntimeScoreSharedCandidate,
} from '@blue/engine-client';
import type { SharedPlaybackEngineHandle } from './engine-bridge';
import type {
  ProjectAudioAuditionPending,
  ProjectAudioAuditionRun,
} from '../shared/project-performance';

type Transport = NonNullable<SharedPlaybackEngineHandle['audition']>;
type Timeline = Pick<SharedTransactionSnapshot, 'run' | 'frame' | 'mode' | 'positionBeat'>;
interface RetainedPreview {
  host: Transport;
  release: () => void;
  recovery?: { adoptionMayHaveRun: boolean; beforeRun: bigint };
}
interface Attempt extends ProjectAudioAuditionPending {
  sender: number;
  controller: AbortController;
  cancelStaged?: () => Promise<void>;
}
type AttemptMatch = { requestId: string } | { targetAttemptId: number };

function matchesAttempt(
  attempt: Pick<Attempt, 'callerId' | 'attemptId' | 'requestId'>,
  callerId: string,
  match: AttemptMatch,
) {
  return (
    attempt.callerId === callerId &&
    ('requestId' in match
      ? attempt.requestId === match.requestId
      : attempt.attemptId === match.targetAttemptId)
  );
}

function publicAttempt({
  callerId,
  attemptId,
  requestId,
  target,
}: Attempt): ProjectAudioAuditionPending {
  return { callerId, attemptId, requestId, target };
}

function rejection(r: SharedReceipt) {
  return new Error(`Blue Engine declined the audition (${r.outcome}, ${r.reason}).`);
}

/** The native boundary owns the decision. Main holds media until that owner
 * retires the candidate, proves it has no remaining voices, or closes. */
export class SharedAudition {
  private readonly publishing = new Set<Promise<void>>();
  async settle() {
    await Promise.all(this.publishing);
  }
  // Requests can finish preparing after another purpose has already staged.
  // Allocate native IDs only at publication, independently of renderer requests.
  private requestSequence = 0n;
  private sequence = 0n;
  private command = 0n;
  private attempt?: Attempt;
  private transportIntent = 0;
  private parked?: { host: Transport; epoch: bigint; run: bigint };
  owns(host: Transport) {
    return this.active?.host === host || this.parked?.host === host;
  }
  private active?: {
    run: ProjectAudioAuditionRun;
    host: Transport;
    sender: number;
    candidate: bigint;
  };
  private readonly retained = new Map<bigint, RetainedPreview>();
  private readonly timelines = new WeakMap<Transport, Timeline>();
  private readonly closedHosts = new WeakSet<Transport>();
  private readonly cursor = new WeakMap<Transport, bigint>();
  private readonly polling = new WeakSet<Transport>();
  constructor(private readonly notify: () => void) {}

  get pending() {
    return this.attempt && publicAttempt(this.attempt);
  }
  get sounding() {
    return this.active?.run;
  }
  soundingOn(host: Transport | undefined) {
    return this.active?.host === host ? this.active?.run : undefined;
  }
  get currentTransportIntent() {
    return this.transportIntent;
  }
  begin(sender: number, details: Omit<ProjectAudioAuditionPending, 'requestId'>) {
    this.invalidate();
    const attempt = {
      ...details,
      sender,
      requestId: String(++this.requestSequence),
      controller: new AbortController(),
    };
    this.attempt = attempt;
    this.notify();
    return attempt;
  }
  finish(attempt: Attempt) {
    if (this.attempt === attempt) {
      this.attempt = undefined;
      this.notify();
    }
  }
  invalidate() {
    const intent = ++this.transportIntent;
    const current = this.attempt;
    if (current) {
      this.attempt = undefined;
      current.controller.abort();
      void current.cancelStaged?.().catch(() => {});
      this.notify();
    }
    return intent;
  }
  isTransportCurrent(intent: number) {
    return intent === this.transportIntent;
  }
  cancel(sender: number, callerId: string, match: AttemptMatch) {
    const a = this.attempt;
    if (!a || a.sender !== sender || !matchesAttempt(a, callerId, match)) return false;
    this.invalidate();
    return true;
  }
  matchSounding(host: Transport, sender: number, callerId: string, match: AttemptMatch) {
    const active = this.active;
    if (
      active?.host === host &&
      active.sender === sender &&
      matchesAttempt(active.run, callerId, match)
    )
      return active.run;
  }
  private retire(id: bigint, host: Transport) {
    const use = this.retained.get(id);
    if (use?.host !== host) return;
    this.retained.delete(id);
    if (this.active?.host === host && this.active.candidate === id) this.active = undefined;
    use.release();
  }
  closed(host: Transport) {
    this.closedHosts.add(host);
    for (const [id, use] of this.retained) if (use.host === host) this.retire(id, host);
    if (this.active?.host === host) this.active = undefined;
    if (this.parked?.host === host) this.parked = undefined;
    this.notify();
  }
  private updateTimeline(host: Transport, timeline: Timeline) {
    const prior = this.timelines.get(host);
    if (
      prior &&
      (timeline.run < prior.run || (timeline.run === prior.run && timeline.frame < prior.frame))
    )
      return;
    if (prior?.run === timeline.run && prior.mode === 'parked' && timeline.mode === 'preview')
      return;
    this.timelines.set(host, timeline);
    if (this.parked?.host === host && timeline.mode === 'project' && timeline.run > this.parked.run)
      this.parked = undefined;
    const active = this.active;
    if (active?.host !== host) return;
    const run = BigInt(active.run.runToken);
    if (timeline.run < run) return;
    if (timeline.run !== run || timeline.mode !== 'preview') this.active = undefined;
    else active.run = { ...active.run, positionBeat: timeline.positionBeat };
  }
  private observe(host: Transport, snapshot: SharedTransactionSnapshot) {
    if (this.closedHosts.has(host)) return;
    let cursor = this.cursor.get(host) ?? 0n;
    for (const receipt of snapshot.receipts) {
      if (receipt.sequence <= cursor) continue;
      cursor = receipt.sequence;
      if (receipt.outcome === 'retired' || receipt.outcome === 'cancelled')
        this.retire(receipt.candidate, host);
    }
    this.cursor.set(host, cursor);
    this.updateTimeline(host, snapshot);
    this.notify();
  }
  async poll(host: Transport, owner: RuntimeScoreOwner) {
    if (this.closedHosts.has(host) || this.polling.has(host)) return;
    const uses = [...this.retained].filter(([, use]) => use.host === host);
    if (!uses.length) return;
    const recovering = uses.flatMap(([id, use]) =>
      use.recovery ? [[id, use.recovery] as const] : [],
    );
    this.polling.add(host);
    try {
      const snapshot = await host.readSharedTransaction(owner, this.cursor.get(host));
      if (snapshot.outcome !== 'applied' && snapshot.outcome !== 'expired') return;
      this.observe(host, snapshot);
      // A delivered adoption can still be claimed while status is read. Require a
      // newer run, no audition in progress, and no voices before inferring retirement.
      for (const [id, recovery] of recovering) {
        if (
          snapshot.pendingCandidate !== id &&
          (!recovery.adoptionMayHaveRun ||
            (snapshot.run > recovery.beforeRun &&
              snapshot.mode !== 'preview' &&
              snapshot.voiceCount === 0))
        )
          this.retire(id, host);
      }
    } finally {
      this.polling.delete(host);
    }
  }
  /** Cover the interval from transport submission through the authoritative
   * run update. A later Stop must see the run the engine actually admitted. */
  trackPublication() {
    let resolve!: () => void;
    const publication = new Promise<void>((done) => {
      resolve = done;
    });
    this.publishing.add(publication);
    return () => {
      this.publishing.delete(publication);
      resolve();
    };
  }
  private async decide(
    host: Transport,
    decision: SharedDecision,
    current: () => boolean,
    onDelivery?: () => void,
  ) {
    // Polling may consume this command's receipt before the send resolves.
    let cursor = this.cursor.get(host) ?? 0n;
    let sent = false;
    try {
      const reply = await host.sendSharedTransaction(decision, () => {
        if (!current()) return false;
        sent = true;
        onDelivery?.();
        return true;
      });
      if (reply.outcome !== 'queued') return reply;
    } catch (error) {
      if (!sent || (error instanceof SharedTransactionTransportError && !error.unreliableReply))
        throw error;
    }
    const deadline = Date.now() + 2000;
    while (!this.closedHosts.has(host)) {
      const snapshot = await host.readSharedTransaction(decision.owner, cursor);
      if (snapshot.outcome !== 'applied' && snapshot.outcome !== 'expired') break;
      const receipt = snapshot.receipts.find(
        (r) =>
          r.command === decision.command &&
          r.candidate === decision.candidate &&
          r.outcome !== 'queued' &&
          r.outcome !== 'retired',
      );
      this.observe(host, snapshot);
      if (receipt)
        return receipt.outcome === 'ended' ? { ...receipt, outcome: 'applied' as const } : receipt;
      if (snapshot.outcome === 'expired' || Date.now() >= deadline) break;
      cursor = snapshot.receipts.at(-1)?.sequence ?? cursor;
      await delay(5);
    }
    throw new Error('Blue Engine did not confirm the audition change.');
  }
  async publish(
    attempt: Attempt,
    host: Transport,
    owner: RuntimeScoreOwner,
    prepare: (id: bigint) => Pick<SharedStage, 'score' | 'startBeat' | 'endBeat' | 'machines'>,
    release: () => void,
    current: () => boolean = () => true,
  ) {
    let candidate = 0n;
    const valid = () =>
      this.attempt === attempt &&
      !attempt.controller.signal.aborted &&
      !this.closedHosts.has(host) &&
      current();
    let settled: (() => void) | undefined;
    let transferred = false;
    let stageSent = false;
    let adoptSent = false;
    let beforeRun = 0n;
    try {
      if (!valid()) throw new Error('Audition superseded.');
      // Any previous adoption or transport decision can still advance the run.
      await this.settle();
      if (!valid()) throw new Error('Audition superseded.');
      const status = await host.readSharedTransaction(owner, this.cursor.get(host));
      if (status.outcome !== 'applied' && status.outcome !== 'expired')
        throw new Error('The audition session changed.');
      if (!valid()) throw new Error('Audition superseded.');
      const revisions = await host.dependencies?.();
      if (!valid()) throw new Error('Audition superseded.');
      this.observe(host, status);
      candidate = ++this.sequence;
      const payload = prepare(candidate);
      if (payload.machines && !host.privateMachines)
        throw new Error('This engine cannot audition private Machine instruments.');
      beforeRun = status.run;
      const fence: SharedTransactionFence = {
        owner,
        candidate,
        command: ++this.command,
        epoch: candidate,
        expectedRun: status.run,
        projectRevision: status.projectRevision,
        orchestraRevision: 0n,
        mixerRevision: 0n,
        dependency: 0n,
        ...revisions,
      };
      if (!valid()) throw new Error('Audition superseded.');
      settled = this.trackPublication();
      const use: RetainedPreview = { host, release };
      this.retained.set(candidate, use);
      transferred = true;
      let cancellation: Promise<void> | undefined;
      attempt.cancelStaged = () =>
        !stageSent
          ? Promise.resolve()
          : (cancellation ??= this.decide(
              host,
              { ...fence, command: ++this.command, action: 'cancel' },
              () => !this.closedHosts.has(host),
            ).then((r) => {
              if (r.outcome === 'cancelled' || r.outcome === 'retired')
                this.retire(candidate, host);
            }));
      const stage = await host.sendSharedTransaction({ ...fence, ...payload }, () => {
        if (!valid()) return false;
        stageSent = true;
        return true;
      });
      stageSent = true;
      if (stage.outcome !== 'staged') {
        this.retire(candidate, host);
        throw rejection(stage);
      }
      if (!valid()) throw new Error('Audition superseded.');
      const result = await this.decide(
        host,
        { ...fence, command: ++this.command, action: 'adopt' },
        valid,
        () => {
          adoptSent = true;
        },
      );
      if (result.outcome !== 'applied') throw rejection(result);
      attempt.cancelStaged = undefined;
      use.recovery = { adoptionMayHaveRun: true, beforeRun };
      const timeline = this.timelines.get(host);
      if (
        !this.closedHosts.has(host) &&
        (!timeline || timeline.run <= result.run) &&
        (!this.parked || this.parked.epoch < candidate)
      ) {
        this.parked = { host, epoch: candidate, run: result.run };
        if (timeline?.run === result.run && timeline.mode === 'parked') {
          this.active = undefined;
        } else {
          const positionBeat =
            timeline?.run === result.run ? timeline.positionBeat : payload.startBeat;
          this.active = {
            host,
            candidate,
            sender: attempt.sender,
            run: {
              ...publicAttempt(attempt),
              runToken: String(result.run),
              positionBeat,
            },
          };
          this.updateTimeline(host, {
            mode: 'preview',
            run: result.run,
            frame: result.frame,
            positionBeat,
          });
        }
        this.notify();
      }
    } catch (error) {
      if (transferred) {
        if (
          !stageSent ||
          (!adoptSent && error instanceof SharedTransactionTransportError && !error.unreliableReply)
        )
          this.retire(candidate, host);
        else {
          await attempt.cancelStaged?.().catch(() => {});
          const use = this.retained.get(candidate);
          if (use) use.recovery = { adoptionMayHaveRun: adoptSent, beforeRun };
        }
      }
      throw error;
    } finally {
      settled?.();
      if (!transferred) release();
      this.finish(attempt);
    }
  }
  /** Supply one private event descriptor per route. Apply validates these rows
   * without scheduling them or replacing the accepted project timeline. */
  async applyInstrument(
    host: Transport,
    owner: RuntimeScoreOwner,
    machines: SharedMachineResources,
    current: () => boolean,
  ) {
    if (!current() || this.pending)
      throw new Error(
        'Wait for the current audition request before applying a private instrument.',
      );
    return this.applyPrivateResources(host, owner, () => current() && !this.pending, machines);
  }
  async publishControls(
    host: Transport,
    owner: RuntimeScoreOwner,
    values: readonly SharedMachineControlValue[],
    current: () => boolean,
  ) {
    return this.applyPrivateResources(host, owner, current, undefined, values);
  }
  private async applyPrivateResources(
    host: Transport,
    owner: RuntimeScoreOwner,
    current: () => boolean,
    machines?: SharedMachineResources,
    values?: readonly SharedMachineControlValue[],
  ) {
    const status = await host.readSharedTransaction(owner, this.cursor.get(host));
    if (status.outcome !== 'applied' && status.outcome !== 'expired')
      throw new Error('The Machine session changed.');
    const events =
      machines?.bindings.map(({ eventKey }) => ({
        key: eventKey,
        startBeat: 0,
        endBeat: 1,
        pfields: [1, 0, 1],
      })) ?? [];
    return this.publishScore(
      host,
      {
        owner,
        revision: status.projectRevision + 1n,
        expectedAppliedRevision: status.projectRevision,
        endBeat: 1,
        tailSeconds: 0,
        tempo: [{ beat: 0, bpm: 60, linear: false }],
        events,
        trackKeys: [],
        scoreTrackKeys: events.map(() => 0),
        scoreOrder: events.map((_, i) => i),
        automations: [],
      },
      machines,
      current,
      values,
      'apply',
      status,
    );
  }
  async publishLive(
    host: Transport,
    owner: RuntimeScoreOwner,
    input: ProjectInputBatch,
    machines: SharedMachineResources,
    current: () => boolean,
  ) {
    const status = await host.readSharedTransaction(owner, this.cursor.get(host));
    if (status.outcome !== 'applied' && status.outcome !== 'expired')
      return { ok: false as const, message: 'The Live Machine session changed.' };
    const revisions = await host.dependencies?.();
    if (!current() || status.projectRevision !== input.revision)
      return { ok: false as const, message: 'Project Audio changed while preparing Live notes.' };
    const candidate = ++this.sequence;
    const fence: SharedTransactionFence = {
      owner,
      candidate,
      command: ++this.command,
      epoch: input.epoch,
      expectedRun: status.run,
      projectRevision: status.projectRevision,
      orchestraRevision: 0n,
      mixerRevision: 0n,
      dependency: 0n,
      ...revisions,
    };
    const cancel = () =>
      this.decide(
        host,
        { ...fence, command: ++this.command, action: 'cancel' },
        () => !this.closedHosts.has(host),
      ).catch(() => undefined);
    let stage: SharedReceipt;
    try {
      stage = await host.sendSharedTransaction(
        { ...fence, purpose: 'live', input, machines },
        current,
      );
    } catch (error) {
      if (!current()) {
        await cancel();
        return { ok: false as const, message: 'Live request cancelled.' };
      }
      throw error;
    }
    if (stage.outcome !== 'staged')
      return {
        ok: false as const,
        message: 'Live Machine preparation failed (' + stage.reason + ').',
      };
    if (!current()) {
      await cancel();
      return { ok: false as const, message: 'Live request cancelled.' };
    }
    let adoptionSent = false;
    try {
      const receipt = await this.decide(
        host,
        { ...fence, command: ++this.command, action: 'adopt' },
        current,
        () => {
          adoptionSent = true;
        },
      );
      if (receipt.outcome !== 'applied')
        return {
          ok: false as const,
          message: 'Live Machine admission failed (' + receipt.reason + ').',
        };
      return { ok: true as const };
    } catch (error) {
      const cancellation = await cancel();
      if (cancellation?.outcome === 'cancelled' || (!adoptionSent && !current()))
        return { ok: false as const, message: 'Live request cancelled.' };
      throw error;
    }
  }
  /** Private project publications use the same owner-scoped sequence as previews.
   * A project receipt never updates or releases the sounding preview. */
  publishProject(
    host: Transport | undefined,
    score: RuntimeScoreSharedCandidate,
    machines: SharedMachineResources | undefined,
    current: () => boolean,
    values?: readonly SharedMachineControlValue[],
  ) {
    return this.publishScore(host, score, machines, current, values);
  }

  private async publishScore(
    host: Transport | undefined,
    score: RuntimeScoreSharedCandidate,
    machines: SharedMachineResources | undefined,
    current: () => boolean,
    values?: readonly SharedMachineControlValue[],
    purpose: 'project' | 'apply' = 'project',
    previousStatus?: SharedTransactionSnapshot,
  ) {
    if (!host?.privateMachines)
      throw new Error(
        'This Blue Engine cannot play private Machine instruments. Use a compatible engine.',
      );
    const { owner } = score;
    const status =
      previousStatus ?? (await host.readSharedTransaction(owner, this.cursor.get(host)));
    if (status.outcome !== 'applied' && status.outcome !== 'expired')
      throw new Error('The Machine session changed.');
    const revisions = await host.dependencies?.();
    if (!current() || status.projectRevision !== score.expectedAppliedRevision)
      throw new Error('The project changed while preparing the Machine.');
    const candidate = ++this.sequence;
    const fence: SharedTransactionFence = {
      owner,
      candidate,
      command: ++this.command,
      epoch: candidate,
      expectedRun: status.run,
      projectRevision: status.projectRevision,
      orchestraRevision: 0n,
      mixerRevision: 0n,
      dependency: 0n,
      ...revisions,
    };
    const stage = await host.sendSharedTransaction(
      {
        ...fence,
        purpose,
        startBeat: 0,
        endBeat: score.endBeat,
        score,
        machines,
        values,
      },
      current,
    );
    if (stage.outcome !== 'staged')
      throw new Error(
        'Machine instruments could not be prepared (' +
          stage.reason +
          '). Check the instrument body and its route.',
      );
    try {
      if (!current()) throw new Error('Machine preparation superseded.');
      const applied = await this.decide(
        host,
        { ...fence, command: ++this.command, action: 'adopt' },
        current,
      );
      if (applied.outcome !== 'applied')
        throw new Error('Machine publication failed (' + applied.reason + ').');
      return applied;
    } catch (error) {
      await this.decide(
        host,
        { ...fence, command: ++this.command, action: 'cancel' },
        () => true,
      ).catch(() => {});
      throw error;
    }
  }
  async leave(
    host: Transport,
    owner: RuntimeScoreOwner,
    anchorBeat?: number,
    intent = this.invalidate(),
    requestId?: string,
  ) {
    const parked = this.parked;
    const current = () =>
      this.parked === parked &&
      this.isTransportCurrent(intent) &&
      !this.closedHosts.has(host) &&
      (requestId === undefined || this.soundingOn(host)?.requestId === requestId);
    if (parked?.host !== host || !current() || (!this.active && anchorBeat === undefined))
      return false;
    const snapshot = await host.readSharedTransaction(owner, this.cursor.get(host));
    if (snapshot.outcome !== 'applied' && snapshot.outcome !== 'expired') return false;
    this.observe(host, snapshot);
    if (!current()) return false;
    const revisions = await host.dependencies?.();
    if (!current()) return false;
    const fence = {
      owner,
      command: ++this.command,
      candidate: 0n,
      epoch: this.sequence,
      expectedRun: snapshot.run,
      projectRevision: snapshot.projectRevision,
      orchestraRevision: 0n,
      mixerRevision: 0n,
      dependency: 0n,
      ...revisions,
    };
    const settled = this.trackPublication();
    try {
      const result = await this.decide(
        host,
        anchorBeat === undefined
          ? { ...fence, action: 'stop-preview' }
          : { ...fence, action: 'return-project', anchorBeat },
        current,
      );
      if (result.outcome !== 'applied') throw rejection(result);
      this.updateTimeline(host, {
        mode: 'project',
        run: result.run,
        frame: result.frame,
        positionBeat: anchorBeat ?? 0,
      });
      this.notify();
      return true;
    } catch (error) {
      if (!current()) return false;
      throw error;
    } finally {
      settled();
    }
  }
}
