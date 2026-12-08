import { computeMixerGateState, getMixerRouteSignature, type MixerRouteGraph } from '@blue/data';
import type { RuntimeScorePlaybackStatus } from '../shared/runtime-score-playback';

type Diagnostic = Extract<RuntimeScorePlaybackStatus, { path: 'runtime' }>['diagnostic'];
type Prepared<Snapshot> = { ok: true; snapshot: Snapshot } | { ok: false; reason: string };
export type RuntimeScorePublicationResult =
  | { ok: true; appliedRevision: bigint }
  | { ok: false; message: string; ambiguous?: true };

interface RuntimeScorePublisherOptions<Snapshot> {
  documentId: string;
  revision: bigint;
  prepare(revision: bigint, label?: string): Prepared<Snapshot> | Promise<Prepared<Snapshot>>;
  submit(
    snapshot: Snapshot,
    isCurrent: () => boolean,
    label: string | undefined,
    withGates: boolean,
  ): Promise<RuntimeScorePublicationResult>;
  report(revision: bigint, diagnostic?: Diagnostic): void;
}

interface Publication {
  documentId: string;
  requested: bigint;
  handled: bigint;
  gateRevision?: bigint;
  scheduled: boolean;
  label?: string;
  drive(): Promise<void>;
  report: RuntimeScorePublisherOptions<unknown>['report'];
}

function formatLabeledFailure(reason: string, label?: string): string {
  const trimmedLabel = label?.trim();
  if (!trimmedLabel || reason.includes(trimmedLabel)) return reason;
  return `${trimmedLabel}: ${reason}`;
}

/** Appends explicit stop/play recovery guidance for active-session ineligible edits. */
export function formatRuntimeScoreIneligibleReason(reason: string): string {
  const trimmed = reason.trim();
  if (!trimmed) {
    return 'Runtime Score cannot apply this edit. Stop and play to apply.';
  }
  if (/stop and (?:play|restart)/i.test(trimmed)) return trimmed;
  return trimmed.endsWith('.')
    ? `${trimmed} Stop and play to apply.`
    : `${trimmed}. Stop and play to apply.`;
}

export interface RuntimeScoreSubmissionSnapshot<Candidate> {
  readonly candidate: Candidate;
  readonly startBeat: number;
  readonly loop: { readonly startBeat: number; readonly endBeat: number } | null;
}

export type RuntimeScoreSeekRecovery =
  | 'abandon'
  | { readonly positionBeat: number; readonly isCurrent: () => boolean };

export interface RuntimeScoreSubmissionBridge<Candidate> {
  publishRuntimeScoreRevision(
    candidate: Candidate,
    isCurrent: () => boolean,
  ): Promise<RuntimeScorePublicationResult>;
  getRuntimeScoreRevisionOutcome(
    sessionId: number,
    revision: bigint,
  ): Promise<'applied' | 'not-applied' | 'unknown'>;
  getRuntimeScoreCommandOutcome(
    sessionId: number,
    commandId: bigint,
    intent: RuntimeScoreSeekRecovery,
  ): Promise<'applied' | 'not-applied' | 'unknown'>;
  runtimeScoreControl(
    request: {
      sessionId: number;
      type: 'seek';
      positionBeat: number;
    },
    onUnconfirmed?: (commandId: bigint) => void,
  ): Promise<{ status: 'applied' } | { status: 'rejected' | 'unavailable'; reason: string }>;
  reportRuntimeScoreControlFailure(
    sessionId: number,
    reason: string | undefined,
    expected?: string,
  ): void;
}

export function revisionLoop(loop: { startBeat: number; endBeat: number } | null) {
  return { enabled: loop !== null, startBeat: loop?.startBeat ?? 0, endBeat: loop?.endBeat ?? 0 };
}

/** History owns preview and rollback seeks. Adoption owns committed transport changes. */
export function createRuntimeScoreSubmissionController<
  Candidate extends { revision: bigint },
>(options: {
  bridge: RuntimeScoreSubmissionBridge<Candidate>;
  sessionId: number;
  initialStartBeat: number;
  isOwner: () => boolean;
  isStartCurrent: (beat: number) => boolean;
}) {
  let committedStartBeat = options.initialStartBeat;
  let renderStartGesture: string | undefined;
  let gestureSequence = 0;
  let pendingStart:
    | { revision: bigint; beat: number; reply: Promise<RuntimeScorePublicationResult> }
    | undefined;
  let gestureSeekDue = false;
  let seekWork: Promise<void> | undefined;
  let uncertainSeek: { commandId: bigint; beat: number; sequence: number } | undefined;
  let requestedGestureBeat: number | undefined;
  let reportedSeekFailure: string | undefined;
  const clearSeekFailure = () => {
    if (reportedSeekFailure !== undefined) {
      options.bridge.reportRuntimeScoreControlFailure(
        options.sessionId,
        undefined,
        reportedSeekFailure,
      );
      reportedSeekFailure = undefined;
    }
  };
  const resolveStart = async (valid: () => boolean) => {
    const prior = pendingStart;
    if (!prior) return true;
    // Wait only for a revision that can reposition the cursor. An ordinary note edit never blocks a preview.
    const reply = await prior.reply;
    if (!valid()) return false;
    if (prior !== pendingStart) return pendingStart === undefined;
    const outcome = reply.ok
      ? 'applied'
      : reply.ambiguous
        ? await options.bridge
            .getRuntimeScoreRevisionOutcome(options.sessionId, prior.revision)
            .catch(() => 'unknown')
        : 'not-applied';
    if (!valid()) return false;
    if (prior !== pendingStart) return pendingStart === undefined;
    if (outcome === 'unknown') return false;
    if (outcome === 'applied') committedStartBeat = prior.beat;
    pendingStart = undefined;
    return true;
  };
  const resolveSeek = async () => {
    const prior = uncertainSeek;
    if (!prior) return true;
    const isCurrentSeek = () =>
      options.isOwner() &&
      prior.sequence === gestureSequence &&
      requestedGestureBeat === prior.beat &&
      options.isStartCurrent(prior.beat);
    const intent = isCurrentSeek()
      ? { positionBeat: prior.beat, isCurrent: isCurrentSeek }
      : 'abandon';
    const outcome = await options.bridge
      .getRuntimeScoreCommandOutcome(options.sessionId, prior.commandId, intent)
      .catch(() => 'unknown');
    if (!options.isOwner()) return false;
    if (prior !== uncertainSeek) return uncertainSeek === undefined;
    if (outcome === 'unknown') return false;
    if (outcome === 'applied') committedStartBeat = prior.beat;
    uncertainSeek = undefined;
    return true;
  };
  const seek = async (positionBeat: number, sequence: number, canSend: () => boolean) => {
    const current = () => options.isOwner() && sequence === gestureSequence;
    if (!current()) return;
    if (pendingStart && !(await resolveStart(current))) return;
    if (uncertainSeek && !(await resolveSeek())) return;
    if (!current() || !canSend()) return;
    if (committedStartBeat === positionBeat) {
      gestureSeekDue = false;
      clearSeekFailure();
      return;
    }
    let reason: string;
    try {
      const result = await options.bridge.runtimeScoreControl(
        {
          sessionId: options.sessionId,
          type: 'seek',
          positionBeat,
        },
        (commandId) => {
          uncertainSeek = { commandId, beat: positionBeat, sequence };
        },
      );
      if (!options.isOwner()) return;
      if (result.status === 'applied') {
        committedStartBeat = positionBeat;
        if (current()) {
          gestureSeekDue = false;
          clearSeekFailure();
        }
        return;
      }
      reason = result.reason;
    } catch (error) {
      reason = error instanceof Error ? error.message : String(error);
    }
    if (current()) {
      reportedSeekFailure = reason;
      options.bridge.reportRuntimeScoreControlFailure(options.sessionId, reason);
    }
  };
  const queueSeek = (positionBeat: number, sequence: number, canSend = () => true) => {
    const run = () => seek(positionBeat, sequence, canSend);
    const work = seekWork ? seekWork.then(run) : run();
    seekWork = work;
    void work.finally(() => {
      if (seekWork === work) seekWork = undefined;
    });
    return work;
  };
  return {
    onGestureStartBeat(gestureId: string, positionBeat: number, changesStart: boolean) {
      if (!options.isOwner()) return;
      const sameGesture = gestureId === renderStartGesture;
      if (changesStart) renderStartGesture = gestureId;
      const sameTarget = sameGesture && requestedGestureBeat === positionBeat;
      if (
        gestureId !== renderStartGesture ||
        (sameTarget && (seekWork || committedStartBeat === positionBeat))
      )
        return;
      if (!sameTarget) ++gestureSequence;
      requestedGestureBeat = positionBeat;
      gestureSeekDue = true;
      void queueSeek(positionBeat, gestureSequence);
    },
    async submit(
      snapshot: RuntimeScoreSubmissionSnapshot<Candidate>,
      isCurrent: () => boolean,
    ): Promise<RuntimeScorePublicationResult> {
      const sequence = gestureSequence;
      if (seekWork) await seekWork;
      if (uncertainSeek && !(await resolveSeek())) {
        return {
          ok: false,
          message:
            'The previous ruler seek could not be confirmed. Restore the engine connection or stop and play.',
        };
      }
      if (!isCurrent() || !options.isOwner() || gestureSequence !== sequence) {
        return { ok: false, message: 'The prepared Runtime Score cursor was superseded.' };
      }
      if (
        pendingStart &&
        !(await resolveStart(
          () => isCurrent() && options.isOwner() && gestureSequence === sequence,
        ))
      ) {
        return {
          ok: false,
          message: 'The previous Runtime Score render-start change could not be confirmed.',
        };
      }
      // Mixer and parameter publication queues can outlive the snapshot's render start.
      if (!options.isStartCurrent(snapshot.startBeat)) {
        return { ok: false, message: 'The prepared Runtime Score render start was superseded.' };
      }
      if (
        snapshot.loop &&
        gestureSeekDue &&
        requestedGestureBeat === snapshot.startBeat &&
        committedStartBeat !== snapshot.startBeat
      ) {
        // Loop adoption owns wrapping. Recover the separate ruler seek by its own command identity.
        await queueSeek(snapshot.startBeat, sequence, isCurrent);
        if (
          !isCurrent() ||
          !options.isOwner() ||
          gestureSequence !== sequence ||
          uncertainSeek ||
          committedStartBeat !== snapshot.startBeat
        )
          return {
            ok: false,
            message: reportedSeekFailure ?? 'The Runtime Score ruler seek could not be confirmed.',
          };
      }
      const changesStart = snapshot.startBeat !== committedStartBeat;
      const reanchor = changesStart && !snapshot.loop;
      const valid = () =>
        isCurrent() && options.isOwner() && (!reanchor || gestureSequence === sequence);
      const reply = options.bridge
        .publishRuntimeScoreRevision(
          {
            ...snapshot.candidate,
            loop: revisionLoop(snapshot.loop),
            ...(reanchor ? { reanchorBeat: snapshot.startBeat } : {}),
          },
          valid,
        )
        .catch((error: unknown) => ({
          ok: false as const,
          ambiguous: true as const,
          message: error instanceof Error ? error.message : String(error),
        }));
      const anchor = changesStart
        ? { revision: snapshot.candidate.revision, beat: snapshot.startBeat, reply }
        : undefined;
      if (anchor) pendingStart = anchor;
      const applied = await reply;
      if (applied.ok && options.isOwner() && gestureSequence === sequence) {
        committedStartBeat = snapshot.startBeat;
        if (pendingStart === anchor) pendingStart = undefined;
        gestureSeekDue = false;
        clearSeekFailure();
      } else if (!applied.ok && !applied.ambiguous && pendingStart === anchor) {
        pendingStart = undefined;
      }
      return applied;
    },
  };
}

export interface RuntimeScoreGateChange {
  /** Evaluate after all earlier bank switches have settled. */
  values(): readonly number[];
  /** True when this confirmation covers all independent flags. */
  applied(): boolean;
}

interface GateFlagEdit {
  sequence: number;
  ordinal: number;
  flag: 'muted' | 'solo';
  value: boolean;
}

/** One timeline generation's observed document flags, confirmed audible flags, and unresolved mixed edits. */
export class RuntimeScoreMixerGates {
  private audible: MixerRouteGraph;
  private readonly signature: string;
  private readonly mixed = new Map<string, GateFlagEdit>();
  private readonly independent = new Map<string, GateFlagEdit>();
  private readonly appliedSequence = new Map<string, number>();
  private nextSequence = 0;

  constructor(
    private observed: MixerRouteGraph,
    private readonly liveMixer = false,
  ) {
    this.audible = observed;
    this.signature = getMixerRouteSignature(observed, liveMixer);
  }

  observe(next: MixerRouteGraph, kind: 'only' | 'mixed'): RuntimeScoreGateChange | undefined {
    if (getMixerRouteSignature(next, this.liveMixer) !== this.signature) return undefined;
    const owned = kind === 'mixed' ? this.mixed : this.independent;
    const superseded = kind === 'mixed' ? this.independent : this.mixed;
    for (const node of next.nodes) {
      const previous = this.observed.nodes[node.ordinal]!;
      for (const flag of ['muted', 'solo'] as const) {
        if (node[flag] === previous[flag]) continue;
        const edit = {
          sequence: ++this.nextSequence,
          ordinal: node.ordinal,
          flag,
          value: node[flag],
        };
        const key = node.ordinal + flag;
        owned.set(key, edit);
        superseded.delete(key);
      }
    }
    this.observed = next;
    return kind === 'only' ? this.publication([...this.independent.values()]) : undefined;
  }

  pending(): RuntimeScoreGateChange | undefined {
    return this.mixed.size
      ? this.publication([...this.independent.values(), ...this.mixed.values()])
      : undefined;
  }

  private publication(edits: GateFlagEdit[]): RuntimeScoreGateChange {
    let projected: MixerRouteGraph | undefined;
    return {
      values: () => {
        const nodes = [...this.audible.nodes];
        for (const { ordinal, flag, value, sequence } of edits) {
          if ((this.appliedSequence.get(ordinal + flag) ?? 0) < sequence)
            nodes[ordinal] = { ...nodes[ordinal]!, [flag]: value };
        }
        projected = { ...this.audible, nodes };
        return computeMixerGateState(projected).gates;
      },
      applied: () => {
        if (!projected) return false;
        this.audible = projected;
        for (const edit of edits) {
          const key = edit.ordinal + edit.flag;
          this.appliedSequence.set(
            key,
            Math.max(edit.sequence, this.appliedSequence.get(key) ?? 0),
          );
          if (this.mixed.get(key) === edit) this.mixed.delete(key);
          if (this.independent.get(key) === edit) this.independent.delete(key);
        }
        return this.independent.size === 0;
      },
    };
  }
}

/** Main owns the latest canonical revision. The sidecar acknowledges actual application. */
export class RuntimeScorePublisher {
  private active: Publication | null = null;

  start<Snapshot>(options: RuntimeScorePublisherOptions<Snapshot>): void {
    const publication: Publication = {
      documentId: options.documentId,
      requested: options.revision,
      handled: options.revision,
      scheduled: false,
      report: options.report,
      drive: () => this.publish(publication, options),
    };
    this.active = publication;
  }

  stop(): void {
    this.active = null;
  }

  onCommit(
    documentId: string,
    documentRevision: number,
    label?: string,
    gates: 'only' | 'mixed' | 'none' = 'none',
  ): void {
    const publication = this.active;
    if (!publication || publication.documentId !== documentId) return;
    if (gates === 'only') return;
    const revision = BigInt(documentRevision) + 1n;
    if (revision <= publication.requested) return;
    const normalizedLabel = label?.trim() || undefined;
    if (gates === 'mixed') publication.gateRevision = revision;
    publication.requested = revision;
    publication.label = normalizedLabel;
    publication.report(revision, {
      kind: 'pending',
      reason: normalizedLabel
        ? `Preparing ${normalizedLabel}`
        : 'Preparing the latest Score revision',
    });
    this.schedule(publication);
  }

  private schedule(publication: Publication): void {
    if (publication.scheduled) return;
    publication.scheduled = true;
    queueMicrotask(() => {
      void publication.drive();
    });
  }

  private async publish<Snapshot>(
    publication: Publication,
    options: RuntimeScorePublisherOptions<Snapshot>,
  ): Promise<void> {
    const isCurrent = () => this.active === publication;
    if (!isCurrent()) return;
    const revision = publication.requested;
    const label = publication.label;
    try {
      const ready = await options.prepare(revision, label);
      if (!isCurrent() || publication.requested !== revision) return;
      if (!ready.ok) {
        options.report(revision, {
          kind: 'failed',
          reason: formatLabeledFailure(ready.reason, label),
        });
        return;
      }
      const gateRevision = publication.gateRevision;
      const result = await options.submit(
        ready.snapshot,
        () => isCurrent() && publication.requested === revision,
        label,
        gateRevision !== undefined,
      );
      if (result.ok && publication.gateRevision === gateRevision)
        publication.gateRevision = undefined;
      if (!isCurrent() || publication.requested !== revision) return;
      if (result.ok && result.appliedRevision === revision) {
        options.report(revision);
      } else {
        options.report(revision, {
          kind: 'failed',
          reason: formatLabeledFailure(
            result.ok ? 'The engine did not apply this Score revision' : result.message,
            label,
          ),
        });
      }
    } catch (error) {
      if (isCurrent() && publication.requested === revision) {
        options.report(revision, {
          kind: 'failed',
          reason: formatLabeledFailure(
            error instanceof Error ? error.message : String(error),
            label,
          ),
        });
      }
    } finally {
      publication.handled = revision;
      publication.scheduled = false;
      if (isCurrent() && publication.handled < publication.requested) {
        this.schedule(publication);
      }
    }
  }
}

/**
 * Enables Runtime Score only on proven qualified profiles (`darwin-arm64`) or
 * explicit unpackaged test-profile runs (`BLUE_RUNTIME_SCORE_TEST_PROFILE=1`),
 * unless explicitly disabled with `BLUE_RUNTIME_SCORE_TEST_PROFILE=0`.
 */
export function isRuntimeScoreProfileEnabled(options: {
  platform: NodeJS.Platform;
  arch: string;
  isPackaged: boolean;
  testProfileEnv?: string;
}): boolean {
  if (options.testProfileEnv === '0') return false;
  return (
    (options.platform === 'darwin' && options.arch === 'arm64') ||
    (!options.isPackaged && options.testProfileEnv === '1')
  );
}

/** Preflight the selected settings before building the detached Score. The sidecar checks the actual compiled configuration. */
export function runtimeScoreProfileReason(
  options: Parameters<typeof isRuntimeScoreProfileEnabled>[0] & {
    sampleRate: number;
    ksmps: number;
    options: readonly string[];
  },
): string | undefined {
  if (!isRuntimeScoreProfileEnabled(options)) {
    return 'Runtime Score is disabled for this platform or profile.';
  }
  if (options.sampleRate !== 48_000 || options.ksmps !== 64) {
    return 'Runtime Score is qualified at 48 kHz with 64-frame blocks.';
  }
  const backend = options.options.filter((option) => option.startsWith('-+rtaudio=')).at(-1);
  const output = options.options
    .filter(
      (option) =>
        option.startsWith('-o') ||
        option.startsWith('--output') ||
        option === '-n' ||
        option === '--nosound',
    )
    .at(-1);
  if (backend !== '-+rtaudio=null' || output !== '-odac') {
    return 'Runtime Score is qualified with the null audio backend and DAC output.';
  }
  return undefined;
}

interface SharedPlaybackFormat {
  sampleRate: number;
  ksmps: number;
  channels: number;
  zeroDbFS: number;
}

type SharedPlaybackUnavailable = {
  eligible: false;
  code: 'protocol' | 'engine' | 'runtime' | 'program' | 'device' | 'profile' | 'qualification';
  reason: string;
  matchingProfile?: SharedPlaybackFormat;
};

const sharedReadinessFailure = {
  'no-engine': {
    code: 'engine',
    reason: 'Prepare the shared orchestra before enabling project audio.',
  },
  'incompatible-runtime': {
    code: 'runtime',
    reason: 'Use a qualified double-precision Csound 7 runtime.',
  },
  'unsupported-program': {
    code: 'program',
    reason:
      'This orchestra cannot preserve its timing in shared playback. Use the established Score or Clips controls.',
  },
  'unavailable-device': { code: 'device', reason: 'Select an available stereo output device.' },
  'profile-mismatch': {
    code: 'profile',
    reason: 'The compiled audio format does not match the requested settings.',
  },
  'stale-owner': {
    code: 'engine',
    reason: 'The project audio session changed. Start the current project again.',
  },
} as const;

/** Checks the negotiated engine, compiled format and release qualification before taking project output. */
export function preflightSharedPlayback(options: {
  handshake: boolean;
  engine?: {
    readiness: keyof typeof sharedReadinessFailure | 'ready';
    backend: 'null' | 'hardware';
    format: SharedPlaybackFormat;
  };
  realtime: SharedPlaybackFormat;
  disk: SharedPlaybackFormat;
  testing: boolean;
  packaged: boolean;
  deviceHarness?: boolean;
  useMatchingRunProfile?: boolean;
}): SharedPlaybackUnavailable | { eligible: true } {
  if (!options.handshake)
    return {
      eligible: false,
      code: 'protocol',
      reason: 'This Blue Engine does not support shared Score and Clips playback.',
    };
  const { engine, realtime, disk } = options;
  if (!engine) return { eligible: false, ...sharedReadinessFailure['no-engine'] };
  if (engine.readiness !== 'ready')
    return { eligible: false, ...sharedReadinessFailure[engine.readiness] };

  const sameFormat = (left: SharedPlaybackFormat, right: SharedPlaybackFormat) =>
    left.sampleRate === right.sampleRate &&
    left.channels === right.channels &&
    left.ksmps === right.ksmps &&
    left.zeroDbFS === right.zeroDbFS;
  if (
    (realtime.sampleRate !== 44_100 && realtime.sampleRate !== 48_000) ||
    realtime.channels !== 2 ||
    realtime.ksmps !== 64 ||
    !Number.isFinite(realtime.zeroDbFS) ||
    realtime.zeroDbFS <= 0 ||
    !sameFormat(engine.format, realtime)
  )
    return {
      eligible: false,
      code: 'profile',
      reason:
        'Shared playback requires an actual stereo 44.1 or 48 kHz output with 64-frame control blocks.',
    };
  if (!sameFormat(realtime, disk) && !options.useMatchingRunProfile)
    return {
      eligible: false,
      code: 'profile',
      reason:
        'Realtime and Disk synthesis settings differ. Use the realtime format for this run or continue established playback.',
      matchingProfile: { ...realtime },
    };
  if (engine.backend === 'hardware' ? !options.deviceHarness : options.packaged || !options.testing)
    return {
      eligible: false,
      code: 'qualification',
      reason: 'Shared playback requires packaged audio-device qualification for this profile.',
    };
  return { eligible: true };
}
