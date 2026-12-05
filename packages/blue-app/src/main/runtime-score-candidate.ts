import type { RuntimeScorePublicationResult } from './runtime-score-publication';
import type { RuntimeScorePreparation } from '@blue/data';
import type { BatchChannelWriteResult, RuntimeScoreCandidate } from '@blue/engine-client';
import { getAutomationResolutionText, mapAutomationCurve } from './engine-bridge';

type EligibleRuntimeScore = Extract<RuntimeScorePreparation, { eligible: true }>;
type RuntimeScoreCandidateBody = Omit<RuntimeScoreCandidate, 'owner' | 'expectedAppliedRevision'>;

type FixedChannel = { name: string; value: number };
type RevisionOutcome = () => Promise<'applied' | 'not-applied' | 'unknown'>;

/** Timeline-generation ownership of fixed mixer values across Score adoption and live writes. */
export class RuntimeScoreFixedChannels {
  readonly parameters: ReadonlySet<string>;
  private readonly values = new Map<string, number>();
  private readonly latestLiveRevision = new Map<string, bigint>();
  private readonly pending = new Map<string, Promise<void>>();
  // Admission to the channel FIFO is enough to send another live control. A Score
  // revision must name admitted values so native can wait for their actual consumption.
  private readonly queued = new Set<string>();
  private readonly unconfirmedWrites = new Set<string>();
  private readonly uncertain = new Map<string, RevisionOutcome>();

  constructor(initial: RuntimeScoreCandidateBody) {
    for (const { name, value } of initial.fixedChannels ?? []) this.values.set(name, value);
    this.parameters = new Set([...this.values.keys(), ...initial.automations.map((a) => a.name)]);
  }

  private reserve(names: readonly string[]) {
    const predecessors = new Set(names.flatMap((name) => this.pending.get(name) ?? []));
    let release!: () => void;
    const done = new Promise<void>((resolve) => {
      release = resolve;
    });
    for (const name of names) this.pending.set(name, done);
    return {
      ready: Promise.all(predecessors),
      finish: () => {
        for (const name of names) if (this.pending.get(name) === done) this.pending.delete(name);
        release();
      },
    };
  }

  /** The legacy batch command has no identity for fencing a delayed packet after a lost reply. */
  async writeLive(
    entries: readonly FixedChannel[],
    send: () => Promise<BatchChannelWriteResult>,
  ): Promise<BatchChannelWriteResult> {
    const names = entries
      .filter((entry) => this.parameters.has(entry.name))
      .map((entry) => entry.name);
    if (names.some((name) => this.unconfirmedWrites.has(name)))
      return {
        ok: false,
        message: 'A previous live mixer write is unconfirmed. Stop and play to recover.',
      };
    for (const name of names) this.unconfirmedWrites.add(name);
    let reply: BatchChannelWriteResult;
    try {
      reply = await send();
    } catch (error) {
      reply = {
        ok: false,
        ambiguous: true,
        message: error instanceof Error ? error.message : String(error),
      };
    }
    for (const name of names) {
      if (reply.ambiguous) this.values.delete(name);
      else this.unconfirmedWrites.delete(name);
    }
    return reply;
  }

  /** Only an outstanding, enrolled write can outlive its watchdog without fencing the performance. */
  fenceTimedOutWrite(names: readonly string[]): boolean {
    if (
      !names.every((name) => this.parameters.has(name)) ||
      !names.some((name) => this.unconfirmedWrites.has(name))
    )
      return false;
    // The waiter can no longer confirm a value. A later covering revision must
    // include it even if its authored value equals the cached pre-preview value.
    for (const name of names) this.values.delete(name);
    return true;
  }

  /** A preview shares the engine ordering but never advances the confirmed canonical values. */
  beginLive(channels: readonly FixedChannel[], revision?: bigint) {
    const entries = channels.filter(({ name }) => this.parameters.has(name));
    const names = entries.map((entry) => entry.name);
    if (revision !== undefined)
      for (const name of names) this.latestLiveRevision.set(name, revision);
    const slot = this.reserve(names);
    return {
      ready: async () => {
        await slot.ready;
        if (names.some((name) => this.unconfirmedWrites.has(name))) return false;
        const checks = new Set(names.flatMap((name) => this.uncertain.get(name) ?? []));
        for (const check of checks) {
          if ((await check().catch(() => 'unknown')) === 'unknown') return false;
          for (const name of names)
            if (this.uncertain.get(name) === check) this.uncertain.delete(name);
        }
        if (revision !== undefined) for (const name of names) this.values.delete(name);
        return true;
      },
      applied: (name: string, value: number) => {
        if (!this.parameters.has(name)) return;
        if (revision === undefined) {
          this.queued.delete(name);
        } else {
          this.values.set(name, value);
          this.queued.add(name);
        }
      },
      finish: slot.finish,
    };
  }

  async publish(
    candidate: RuntimeScoreCandidateBody,
    submit: (
      candidate: RuntimeScoreCandidateBody & { fixedChannels: readonly FixedChannel[] },
    ) => Promise<RuntimeScorePublicationResult>,
    recover: RevisionOutcome,
  ): Promise<RuntimeScorePublicationResult> {
    // Only reserve fixed values this candidate may change. Unrelated faders can continue immediately.
    const needsFixedWrite = ({ name, value }: FixedChannel) =>
      this.values.get(name) !== value || this.queued.has(name) || this.unconfirmedWrites.has(name);
    const authored = (candidate.fixedChannels ?? []).filter(
      (entry) =>
        (this.latestLiveRevision.get(entry.name) ?? 0n) <= candidate.revision &&
        (needsFixedWrite(entry) || this.pending.has(entry.name)),
    );
    const automated = candidate.automations.map((a) => a.name);
    const slot = this.reserve([...authored.map((entry) => entry.name), ...automated]);
    await slot.ready;
    const fixedChannels = authored.filter(needsFixedWrite);
    const touched = [...fixedChannels.map((entry) => entry.name), ...automated];
    const markUncertain = () => {
      for (const name of touched) {
        this.values.delete(name);
        this.uncertain.set(name, recover);
      }
    };
    try {
      if (touched.some((name) => this.unconfirmedWrites.has(name))) {
        return {
          ok: false,
          message: 'A previous live mixer write is unconfirmed. Stop and play to recover.',
        };
      }
      const result = await submit({ ...candidate, fixedChannels });
      if (result.ok) {
        for (const name of touched) {
          this.uncertain.delete(name);
          this.queued.delete(name);
        }
        for (const name of automated) this.values.delete(name);
        for (const { name, value } of fixedChannels) this.values.set(name, value);
      } else if (result.ambiguous) markUncertain();
      return result;
    } catch (error) {
      markUncertain();
      throw error;
    } finally {
      slot.finish();
    }
  }
}

export function makeRuntimeScoreCandidate(
  prepared: EligibleRuntimeScore,
  revision: bigint,
  keys: Map<string, bigint>,
): RuntimeScoreCandidateBody {
  const events = prepared.events.map((event) => {
    let key = keys.get(event.key);
    if (key === undefined) {
      if (keys.size >= 65_536) {
        throw new Error(
          'Runtime Score source identity capacity was reached. Stop and play to rebuild.',
        );
      }
      key = BigInt(keys.size) + 1n;
      keys.set(event.key, key);
    }
    return { ...event, key };
  });
  const byName = new Map(
    (prepared.startup.parameters ?? []).flatMap((parameter) => {
      const name = parameter.getCompilationVarName();
      return name ? [[name, parameter] as const] : [];
    }),
  );
  const fixedChannels: { name: string; value: number }[] = [];
  const automations = [];
  for (const [name, parameter] of byName) {
    if (!parameter.isAutomationEnabled() || parameter.getPointCount() < 2) {
      fixedChannels.push({ name, value: parameter.getValue(0) });
      continue;
    }
    automations.push({
      name,
      curve: mapAutomationCurve(parameter.getCurve()),
      enabled: true,
      resolutionDecimal: getAutomationResolutionText(parameter),
      points: parameter.getPoints(),
    });
  }
  return {
    revision,
    endBeat: prepared.endBeat,
    tailSeconds: prepared.tailSeconds,
    tempo: prepared.tempo,
    events,
    automations,
    fixedChannels,
  };
}
