import type { RuntimeScorePublicationResult } from './runtime-score-publication';
import { isStartupFunctionTable } from '@blue/data';
import type { LiveMixerEntry, RuntimeScorePreparation, SharedScorePreparation } from '@blue/data';
import {
  encodeRuntimeScoreSharedPublish,
  type BatchChannelWriteResult,
  type RuntimeScoreCandidate,
  type RuntimeScoreClip,
  type RuntimeScoreLimits,
  type RuntimeScoreSharedCandidate,
  type RuntimeScoreSharedResult,
} from '@blue/engine-client';
import { getAutomationResolutionText, mapAutomationCurve } from './engine-bridge';

type EligibleRuntimeScore = Extract<RuntimeScorePreparation, { eligible: true }>;
type RuntimeScoreCandidateBody = Omit<RuntimeScoreCandidate, 'owner' | 'expectedAppliedRevision'>;
type AudibleMixerEffect = (effect: Extract<LiveMixerEntry, { kind: 'effect' }>) => boolean;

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

/** The wire only admits numeric public IDs. A named target must be diagnosed on Clear. */
export function wireTrackTarget(
  assignment: { originalP1: string; assignable: boolean } | undefined,
  eligible: boolean,
) {
  if (!eligible || !assignment) return undefined;
  const value = /^\d+(?:\.\d+)?$/.test(assignment.originalP1) ? Number(assignment.originalP1) : NaN;
  return {
    assignable: assignment.assignable,
    originalP1: value >= 1 && value < 32768 ? value : null,
  };
}

export function makeRuntimeScoreCandidate(
  prepared: EligibleRuntimeScore,
  revision: bigint,
  keys: Map<string, bigint>,
  isMixerEffectAudible?: AudibleMixerEffect,
  trackTargets?: ReadonlyMap<string, number>,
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
    const { trackTarget, ...fields } = event;
    const target = wireTrackTarget(
      trackTarget,
      'trackId' in event &&
        typeof event.trackId === 'string' &&
        trackTargets?.has(event.trackId) === true,
    );
    return { ...fields, key, ...(target && { trackTarget: target }) };
  });
  const excluded = new Set(
    isMixerEffectAudible
      ? prepared.startup.liveMixer?.sites.flatMap(({ entries }) =>
          entries.flatMap((entry) =>
            entry.kind === 'effect' && !isMixerEffectAudible(entry)
              ? entry.numericBindings.map(({ channel }) => channel)
              : [],
          ),
        )
      : [],
  );
  const byName = new Map(
    (prepared.startup.parameters ?? []).flatMap((parameter) => {
      const name = parameter.getCompilationVarName();
      return name && !excluded.has(name) ? [[name, parameter] as const] : [];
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

/** Shared bindings keep numeric wire keys stable across accepted document revisions. */
export interface SharedPlaybackKeys {
  readonly tracks: Map<string, number>;
  /** Only for sessions with negotiated structural revisions. */
  readonly trackTargets?: ReadonlyMap<string, number>;
  readonly events: Map<string, bigint>;
}

export interface SharedScoreMedia {
  readonly mediaId: bigint;
  readonly mediaRevision: bigint;
  readonly path: string;
  readonly name: string;
}

export type PreparedSharedScore = Extract<SharedScorePreparation, { eligible: true }> & {
  readonly scoreMedia: ReadonlyMap<string, SharedScoreMedia>;
};

export function describeSharedReaderRejection(
  result: RuntimeScoreSharedResult,
  labels: { score?: string; clip?: string; track?: string } = {},
): string | undefined {
  const diagnostic = result.readerDiagnostic;
  if (!diagnostic) return undefined;
  const target = diagnostic.clipInstanceId
    ? labels.clip
      ? `Clip “${labels.clip}”`
      : 'The selected Clip'
    : labels.score
      ? `Score recording “${labels.score}”`
      : 'The Score recording';
  const track = labels.track ? ` on Track “${labels.track}”` : '';
  const advice = {
    'invalid-binding':
      'has no valid prepared file binding. Relink the original recording and try again.',
    'invalid-entry':
      'has an entry outside the prepared audio. Adjust the excerpt or relink the recording.',
    unsupported:
      'uses an unsupported format or sample rate. Relink a supported mono or stereo WAV or AIFF recording.',
    unreadable: 'could not be opened. Check the file and its permissions, then relink it.',
    'non-finite': 'contains invalid audio samples. Relink a clean copy of the recording.',
    capacity:
      'would exceed the prepared audio capacity. Use a shorter recording or turn project audio off to release its current readers.',
  }[diagnostic.issue];
  return `${target}${track} ${advice}`;
}

/** Stages one complete revision and reserves identities only after all validation succeeds. */
export function makeSharedPlaybackCandidate(
  prepared: PreparedSharedScore,
  identity: Pick<RuntimeScoreSharedCandidate, 'owner' | 'revision' | 'expectedAppliedRevision'>,
  keys: SharedPlaybackKeys,
  limits: RuntimeScoreLimits,
  clips: readonly RuntimeScoreClip[] = [],
  grid: RuntimeScoreSharedCandidate['clipLaunchGrid'] = [],
  readerEntries: RuntimeScoreSharedCandidate['readerEntries'] = [],
  isMixerEffectAudible?: AudibleMixerEffect,
): RuntimeScoreSharedCandidate {
  if (prepared.scoreSource !== 'csound') qualifySharedPlaybackOrchestra(prepared.startup);
  const trackKeys = new Map(keys.tracks);
  const eventKeys = new Map(keys.events);
  const inventory = prepared.trackIds.map((id) => {
    const existing = trackKeys.get(id);
    if (existing !== undefined) return existing;
    if (trackKeys.size >= 65_536)
      throw new Error(
        'Shared playback Track identity capacity was reached. Restart project audio.',
      );
    const key = trackKeys.size + 1;
    trackKeys.set(id, key);
    return key;
  });
  const legacyBody = makeRuntimeScoreCandidate(
    prepared,
    identity.revision,
    eventKeys,
    isMixerEffectAudible,
    keys.trackTargets,
  );
  // Initial lanes use the same stock Score instruments as a saved render.
  // Newly encountered effect lanes follow the native playback clock.
  const stockLanes = new Set(prepared.startup.sharedEffectAutomation);
  const effectChannels = new Set(
    prepared.startup.liveMixer?.sites.flatMap(({ entries }) =>
      entries.flatMap((entry) =>
        entry.kind === 'effect' ? entry.numericBindings.map(({ channel }) => channel) : [],
      ),
    ),
  );
  const candidate: RuntimeScoreSharedCandidate = {
    ...legacyBody,
    automations: legacyBody.automations.filter(
      ({ name }) => effectChannels.has(name) && !stockLanes.has(name),
    ),
    ...identity,
    clips,
    clipLaunchGrid: grid,
    trackKeys: inventory,
    trackInstrumentTargets:
      keys.trackTargets &&
      Array.from(keys.trackTargets, ([id, target]) => ({
        trackKey: trackKeys.get(id)!,
        target,
      })).filter(({ trackKey }) => inventory.includes(trackKey)),
    scoreTrackKeys: prepared.events.map(({ trackId }) =>
      trackId === null ? 0 : trackKeys.get(trackId)!,
    ),
    scoreOrder: prepared.events.map(({ sourceOrder }) => sourceOrder),
    readerEntries: [
      ...prepared.events.flatMap(({ key: source, readerEntry }, index) => {
        if (!readerEntry) return [];
        const media = prepared.scoreMedia.get(source);
        if (!media) throw new Error('The Score reader has no verified media binding.');
        const key = legacyBody.events[index]!.key;
        return [
          {
            clipInstanceId: 0n,
            eventKey: key,
            mediaId: media.mediaId,
            mediaRevision: media.mediaRevision,
            renderedStart: BigInt(readerEntry.renderedStart),
            renderedEnd: BigInt(readerEntry.renderedEnd),
            entryFrame: BigInt(readerEntry.entryFrame),
          },
        ];
      }),
      ...readerEntries,
    ],
  };
  const eventCount =
    candidate.events.length + clips.reduce((count, clip) => count + clip.events.length, 0);
  if (
    eventCount > limits.events ||
    encodeRuntimeScoreSharedPublish(candidate).length - 5 > limits.candidateBytes
  ) {
    throw new Error('The combined Score and Clips revision exceeds the audio engine capacity.');
  }
  for (const [id, key] of trackKeys) keys.tracks.set(id, key);
  for (const [id, key] of eventKeys) keys.events.set(id, key);
  return candidate;
}

export function qualifySharedPlaybackOrchestra({
  csdText: csd,
  liveOrchestra,
  liveOnlyAlwaysOnNotes,
}: Pick<
  PreparedSharedScore['startup'],
  'csdText' | 'liveOrchestra' | 'liveOnlyAlwaysOnNotes'
>): void {
  const orchestra = /<CsInstruments>([\s\S]*?)<\/CsInstruments>/.exec(csd)?.[1];
  const score = /<CsScore>([\s\S]*?)<\/CsScore>/.exec(csd)?.[1];
  if (!orchestra || !score) throw new Error('The shared playback graph is incomplete.');
  const program = orchestra.replace(/\/\*[\s\S]*?\*\/|"(?:\\.|[^"\\])*"|;[^\n]*/g, (text) =>
    text.startsWith('"') ? '""' : ' ',
  );
  const autonomous = /\b(alwayson|turnon)\b[ \t]*(?=[^\s=,])/.exec(program)?.[1];
  if (autonomous) {
    throw new Error(
      `The orchestra starts an instrument with ${autonomous}, which prevents shared playback. You can play Score or Clips separately.`,
    );
  }
  for (const match of program.matchAll(/\bseed(?:\s*\(\s*([^)\r\n]*)\)|[ \t]+([^\r\n]*))/g)) {
    // A seed of zero reads system time. An expression cannot prove a reproducible seed.
    const literal = (match[1] ?? match[2] ?? '').trim();
    const seed = /^\+?\d+$/.test(literal) ? Number(literal) : NaN;
    if (!Number.isSafeInteger(seed) || seed <= 0 || seed >= 2 ** 32) {
      throw new Error(
        'Shared playback requires a fixed positive integer for the orchestra’s random seed. You can play Score or Clips separately.',
      );
    }
  }
  // Only the compiler's immutable, self-contained BSB definitions may use
  // local reinitialization, self-release and validated child events. Keep
  // checking every other opcode, including those in effects and UDOs.
  const pinned = new Set(liveOrchestra?.pinnedInstrumentAddresses);
  const fixedOpcodes = new Set(liveOrchestra?.fixedOpcodeNames);
  const checked = pinned.size
    ? program
        .replace(/^[ \t]*opcode[ \t]+(\w+)\b[\s\S]*?^[ \t]*endop\b/gm, (body, name) =>
          fixedOpcodes.has(name) ? body.replace(/\breinit\b/g, ' ') : body,
        )
        .replace(/^[ \t]*instr[ \t]+(\d+)[ \t]*\r?\n[\s\S]*?^[ \t]*endin\b/gm, (body, id) =>
          pinned.has(Number(id)) ? body.replace(/\b(?:reinit|turnoff|event)\b/g, ' ') : body,
        )
    : program;
  const unsupported =
    /\b(?:timek|times|date|date_i|rtclock|clockon|clockoff|opentext|printks|fout|fin|sensekey|midiin|inch|inh|ino|inq|ins|in32|in|OSCinit|OSCinitM|OSClisten|event|event_i|schedule|schedulek|schedwhen|schedkwhen|schedkwhennamed|scoreline|scorelinei|scoreline_i|readscore|evalstr|compilestr|compileorc|turnoff2?|reinit)\b|\bplay(?=[ \t]*\()|#\s*include\b/.exec(
      checked,
    )?.[0];
  if (unsupported) {
    throw new Error(
      `Shared playback is unavailable because the orchestra uses ${unsupported.replace(/\s/g, '')}. You can play Score or Clips separately.`,
    );
  }
  // A Live-only host starts the generated helpers without playing the timeline.
  // Consume each exact note once, including for named instruments.
  const pendingHelpers = new Set(liveOnlyAlwaysOnNotes);
  let pinnedMixer = liveOrchestra?.mixerAddress;
  for (const line of score.split(/\r?\n/)) {
    const statement = line.split(';', 1)[0]!.trim();
    if (isStartupFunctionTable(statement) || pendingHelpers.delete(statement)) continue;
    if (pinnedMixer !== undefined && statement.replace(/\s+/g, ' ') === `i ${pinnedMixer} 0 -1`) {
      pinnedMixer = undefined;
      continue;
    }
    if (
      statement &&
      !/^(?:e|f\s+0\s+z|t\s+[\d.eE+\-\s]+|i\s*"BlueMixer"\s+0(?:\.0)?\s+-1)$/.test(
        statement.replaceAll('\t', ' '),
      )
    ) {
      throw new Error(
        'To hear the notes or startup events in this project’s Global Score, start Score playback.',
      );
    }
  }
  if (pendingHelpers.size)
    throw new Error('A generated always-on instrument is missing its startup note.');
}
