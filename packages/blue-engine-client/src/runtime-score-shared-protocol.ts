import { CMD_RUNTIME_SCORE_SHARED_CONTROL, CMD_RUNTIME_SCORE_SHARED_READ } from './protocol';
import {
  MAX_RUNTIME_SCORE_BYTES,
  MAX_RUNTIME_SCORE_CLIPS,
  MAX_RUNTIME_SCORE_EVENTS,
  type RuntimeScoreLimits,
  type RuntimeScoreOwner,
  type RuntimeScoreTransportState,
} from './runtime-score-protocol';

const kinds = [
  'publish',
  'play',
  'pause',
  'resume',
  'seek',
  'set-loop',
  'stop',
  'join-score',
  'reserve',
  'ready',
  'cancel',
  'stop-all-clips',
  'stop-clip',
] as const;
const grids = ['immediate', 'bar', 'half', 'beat', 'eighth', 'sixteenth'] as const;
const sourceKinds = ['score', 'clip', 'stopped'] as const;
const entryModes = ['triggerFromStart', 'legatoFromClip', 'legatoFromProject'] as const;
const resultCodes = [
  'reserved',
  'ready',
  'applied',
  'cancelled',
  'missed',
  'rejected',
  'stale',
  'expired',
  'unavailable',
] as const;
const reasons = [
  'none',
  'capacity',
  'stale-owner',
  'stale-revision',
  'stale-run',
  'conflict',
  'missing-binding',
  'invalid-transport',
  'host-fault',
  'unready',
  'superseded',
  'stale-source',
] as const;
const readerIssues = [
  'invalid-binding',
  'invalid-entry',
  'unsupported',
  'unreadable',
  'non-finite',
  'capacity',
] as const;
const readiness = [
  'ready',
  'no-engine',
  'incompatible-runtime',
  'unsupported-program',
  'unavailable-device',
  'profile-mismatch',
  'stale-owner',
  'host-fault',
] as const;
const transports = [
  'stopped',
  'playing',
  'paused',
  'draining',
  'completed',
] as const satisfies readonly RuntimeScoreTransportState[];

const MAX_RETAINED_RESULTS = 32;
const MAX_PENDING_COMMANDS = 16;
const MAX_VOICE_RECORDS = 4096;

export type RuntimeScoreSharedSource =
  | { kind: 'score' | 'stopped'; instanceId?: never }
  | { kind: 'clip'; instanceId: bigint };

export interface RuntimeScoreSharedBeat {
  beat: number;
  pass: bigint;
}

export interface RuntimeScoreSharedCrossing extends RuntimeScoreSharedBeat {
  frame: bigint;
}

export type RuntimeScoreSharedGrid = (typeof grids)[number];
export type RuntimeScoreSharedKind = (typeof kinds)[number];
export type RuntimeScoreSharedReadiness = (typeof readiness)[number];
export type RuntimeScoreSharedReason = (typeof reasons)[number];

export interface RuntimeScoreSharedChange {
  trackKey: number;
  source: RuntimeScoreSharedSource;
  entry: (typeof entryModes)[number];
}
type LoopRange = { startBeat: number; endBeat: number };
export type RuntimeScoreSharedControl = {
  owner: RuntimeScoreOwner;
  commandId: bigint;
  requiredAppliedRevision: bigint;
  /** The last observed parked or active run token. */
  runToken: bigint;
} & (
  | { kind: 'play'; positionBeat: number; boundedEndBeat?: number }
  | { kind: 'seek'; positionBeat: number; clearBoundedEnd?: true }
  | { kind: 'pause' | 'resume' | 'stop' | 'join-score' }
  | { kind: 'set-loop'; loop: LoopRange | null }
  | {
      kind: 'reserve';
      grid: RuntimeScoreSharedGrid;
      crossing?: RuntimeScoreSharedBeat;
      /** All requested sources are already prepared in the admitted revision. */
      prepared?: boolean;
      changes: readonly RuntimeScoreSharedChange[];
    }
  | { kind: 'ready'; targetCommandId: bigint }
  | { kind: 'cancel'; targetCommandId: bigint; trackKeys?: readonly number[] }
  | { kind: 'stop-all-clips'; grid: RuntimeScoreSharedGrid }
  | { kind: 'stop-clip'; trackKey: number; instanceId: bigint }
);

export interface RuntimeScoreSharedRead {
  owner?: RuntimeScoreOwner;
  afterRecord?: bigint;
}

export interface RuntimeScoreSharedMember {
  trackKey: number;
  source: RuntimeScoreSharedSource;
  entryBeat: number;
}

export interface RuntimeScoreSharedReaderDiagnostic {
  issue: (typeof readerIssues)[number];
  trackKey: number;
  /** Zero identifies a Score event. */
  clipInstanceId: bigint;
  eventKey: bigint;
}

export interface RuntimeScoreSharedResult {
  identity: bigint;
  kind: RuntimeScoreSharedKind;
  code: (typeof resultCodes)[number];
  runToken: bigint;
  revision: bigint;
  targetCommandId: bigint;
  crossing?: RuntimeScoreSharedCrossing;
  effective?: { frame: bigint; order: number };
  reason: RuntimeScoreSharedReason;
  members: readonly RuntimeScoreSharedMember[];
  readerDiagnostic?: RuntimeScoreSharedReaderDiagnostic;
}

export interface RuntimeScoreSharedTrack {
  trackKey: number;
  source: RuntimeScoreSharedSource;
  pending?: {
    commandId: bigint;
    source: RuntimeScoreSharedSource;
    crossing?: RuntimeScoreSharedCrossing;
  };
  /** Position in the active clip cycle at the snapshot frame, frozen during pause. */
  clipPhase?: { phaseFrames: number; cycleFrames: number };
}

export interface RuntimeScoreSharedRelease {
  trackKey: number;
  voiceHandle: bigint;
  generation: bigint;
}

export interface RuntimeScoreSharedRecord {
  sequence: bigint;
  result: RuntimeScoreSharedResult;
  releases: readonly RuntimeScoreSharedRelease[];
  loop?: LoopRange | null;
}

export interface RuntimeScoreSharedLimits extends RuntimeScoreLimits {
  tracks: number;
  clips: number;
  readerEntries: number;
  appliedRecords: number;
}

export interface RuntimeScoreSharedClipRetention {
  instanceId: bigint;
  mediaRevision: bigint;
}

export interface RuntimeScoreSharedScoreReaderRetention {
  mediaId: bigint;
  mediaRevision: bigint;
}

export interface RuntimeScoreSharedSnapshot {
  readiness: RuntimeScoreSharedReadiness;
  owner: RuntimeScoreOwner;
  acceptedRevision: bigint;
  appliedRevision: bigint;
  lastCommandId: bigint;
  frame: bigint;
  runToken: bigint;
  beat: number;
  pass: bigint;
  transport: RuntimeScoreTransportState;
  scoreParticipating: boolean;
  sampleRate: number;
  ksmps: number;
  limits: RuntimeScoreSharedLimits;
  tracks: readonly RuntimeScoreSharedTrack[];
  results: readonly RuntimeScoreSharedResult[];
  overflow: boolean;
  records: readonly RuntimeScoreSharedRecord[];
  /** Post-perform ownership, independent of applied evidence retention. */
  retainedClips?: readonly RuntimeScoreSharedClipRetention[];
  retirementThroughCommandId?: bigint;
  /** PCM owned by active, pending or releasing Score readers. */
  retainedScoreReaders?: readonly RuntimeScoreSharedScoreReaderRetention[];
}

function assertWire(condition: unknown): asserts condition {
  if (!condition) throw new RangeError('Invalid shared Score message');
}

function assertPositive(value: bigint): void {
  assertWire(typeof value === 'bigint' && value > 0n);
}

function assertBeat(value: number): void {
  assertWire(Number.isFinite(value) && value >= 0);
}

function assertRange(startBeat: number, endBeat: number): void {
  assertBeat(startBeat);
  assertBeat(endBeat);
  assertWire(endBeat > startBeat);
}

function assertTrackKeys(keys: readonly number[]): void {
  assertWire(keys.length <= MAX_RUNTIME_SCORE_CLIPS && new Set(keys).size === keys.length);
  for (const key of keys) assertWire(Number.isInteger(key) && key > 0 && key <= 0xffffffff);
}

function sharedRequest(op: number, bytes: number, owner?: RuntimeScoreOwner): Buffer {
  const buffer = Buffer.alloc(5 + bytes);
  buffer.writeUInt8(op);
  buffer.writeUInt32LE(bytes, 1);
  if (owner) {
    assertPositive(owner.sessionId);
    assertPositive(owner.generation);
    buffer.writeBigUInt64LE(owner.sessionId, 5);
    buffer.writeBigUInt64LE(owner.generation, 13);
  }
  return buffer;
}

export function encodeRuntimeScoreSharedRead(
  { owner, afterRecord = 0n }: RuntimeScoreSharedRead = {},
  includeClipPhase = false,
): Buffer {
  assertWire(owner || afterRecord === 0n);
  const buffer = sharedRequest(
    CMD_RUNTIME_SCORE_SHARED_READ,
    (owner ? 24 : 0) + (includeClipPhase ? 1 : 0),
    owner,
  );
  if (owner) buffer.writeBigUInt64LE(afterRecord, 21);
  if (includeClipPhase) buffer.writeUInt8(1, buffer.length - 1);
  return buffer;
}

function controlBytes(control: RuntimeScoreSharedControl): number {
  switch (control.kind) {
    case 'play':
      return control.boundedEndBeat === undefined ? 9 : 17;
    case 'seek':
      assertWire(control.clearBoundedEnd === undefined || control.clearBoundedEnd === true);
      return control.clearBoundedEnd ? 9 : 8;
    case 'ready':
      return 8;
    case 'set-loop':
      return control.loop ? 17 : 1;
    case 'stop-all-clips':
      return 1;
    case 'stop-clip':
      return 12;
    case 'cancel': {
      const keys = control.trackKeys ?? [];
      assertTrackKeys(keys);
      return 10 + keys.length * 4;
    }
    case 'reserve':
      assertWire(control.changes.length > 0 && control.changes.length <= MAX_RUNTIME_SCORE_CLIPS);
      return 4 + (control.crossing ? 16 : 0) + control.changes.length * 14;
    default:
      return 0;
  }
}

export function encodeRuntimeScoreSharedControl(control: RuntimeScoreSharedControl): Buffer {
  const kind = kinds.indexOf(control.kind);
  assertWire(kind > 0);
  assertPositive(control.commandId);
  assertPositive(control.requiredAppliedRevision);
  const buffer = sharedRequest(
    CMD_RUNTIME_SCORE_SHARED_CONTROL,
    41 + controlBytes(control),
    control.owner,
  );
  buffer.writeBigUInt64LE(control.commandId, 21);
  buffer.writeBigUInt64LE(control.requiredAppliedRevision, 29);
  buffer.writeBigUInt64LE(control.runToken, 37);
  let offset = buffer.writeUInt8(kind, 45);
  switch (control.kind) {
    case 'play':
    case 'seek':
      assertBeat(control.positionBeat);
      offset = buffer.writeDoubleLE(control.positionBeat, offset);
      if (control.kind === 'play') {
        const end = control.boundedEndBeat;
        offset = buffer.writeUInt8(end === undefined ? 0 : 1, offset);
        if (end !== undefined) {
          assertRange(control.positionBeat, end);
          buffer.writeDoubleLE(end, offset);
        }
      } else if (control.clearBoundedEnd) {
        buffer.writeUInt8(1, offset);
      }
      break;
    case 'set-loop':
      offset = buffer.writeUInt8(control.loop ? 1 : 0, offset);
      if (control.loop) {
        assertRange(control.loop.startBeat, control.loop.endBeat);
        offset = buffer.writeDoubleLE(control.loop.startBeat, offset);
        buffer.writeDoubleLE(control.loop.endBeat, offset);
      }
      break;
    case 'reserve': {
      const grid = grids.indexOf(control.grid);
      assertWire(grid >= 0);
      assertTrackKeys(control.changes.map((change) => change.trackKey));
      offset = buffer.writeUInt8(grid, offset);
      assertWire(control.prepared === undefined || typeof control.prepared === 'boolean');
      offset = buffer.writeUInt8((control.crossing ? 1 : 0) | (control.prepared ? 2 : 0), offset);
      if (control.crossing) {
        assertBeat(control.crossing.beat);
        offset = buffer.writeDoubleLE(control.crossing.beat, offset);
        offset = buffer.writeBigUInt64LE(control.crossing.pass, offset);
      }
      offset = buffer.writeUInt16LE(control.changes.length, offset);
      for (const { trackKey, source, entry } of control.changes) {
        const sourceKind = sourceKinds.indexOf(source.kind);
        const entryMode = entryModes.indexOf(entry);
        assertWire(sourceKind >= 0 && entryMode >= 0);
        if (source.kind === 'clip') assertPositive(source.instanceId);
        else assertWire(source.instanceId === undefined && entryMode === 0);
        offset = buffer.writeUInt32LE(trackKey, offset);
        offset = buffer.writeUInt8(sourceKind, offset);
        offset = buffer.writeBigUInt64LE(source.instanceId ?? 0n, offset);
        offset = buffer.writeUInt8(entryMode, offset);
      }
      break;
    }
    case 'stop-all-clips': {
      const grid = grids.indexOf(control.grid);
      assertWire(grid >= 0);
      buffer.writeUInt8(grid, offset);
      break;
    }
    case 'stop-clip':
      assertTrackKeys([control.trackKey]);
      assertPositive(control.instanceId);
      offset = buffer.writeUInt32LE(control.trackKey, offset);
      buffer.writeBigUInt64LE(control.instanceId, offset);
      break;
    case 'ready':
    case 'cancel':
      assertPositive(control.targetCommandId);
      assertWire(control.targetCommandId !== control.commandId);
      offset = buffer.writeBigUInt64LE(control.targetCommandId, offset);
      if (control.kind === 'cancel') {
        const keys = control.trackKeys ?? [];
        offset = buffer.writeUInt16LE(keys.length, offset);
        for (const key of keys) offset = buffer.writeUInt32LE(key, offset);
      }
      break;
  }
  return buffer;
}

class SharedReader {
  offset = 0;

  constructor(private payload: Buffer) {
    assertWire(Buffer.isBuffer(payload) && payload.length <= MAX_RUNTIME_SCORE_BYTES);
  }

  u8(): number {
    return this.payload.readUInt8(this.offset++);
  }

  u16(): number {
    const value = this.payload.readUInt16LE(this.offset);
    this.offset += 2;
    return value;
  }

  u32(): number {
    const value = this.payload.readUInt32LE(this.offset);
    this.offset += 4;
    return value;
  }

  u64(): bigint {
    const value = this.payload.readBigUInt64LE(this.offset);
    this.offset += 8;
    return value;
  }

  f64(): number {
    const value = this.payload.readDoubleLE(this.offset);
    this.offset += 8;
    return value;
  }

  flag(): boolean {
    const flag = this.u8();
    assertWire(flag <= 1);
    return flag === 1;
  }

  code<T>(values: readonly T[]): T {
    const value = values[this.u8()];
    assertWire(value !== undefined);
    return value;
  }

  done(): void {
    assertWire(this.offset === this.payload.length);
  }
}

function readSource(reader: SharedReader): RuntimeScoreSharedSource {
  const kind = reader.code(sourceKinds);
  const instanceId = reader.u64();
  assertWire((kind === 'clip') === (instanceId !== 0n));
  return kind === 'clip' ? { kind, instanceId } : { kind };
}

function readCrossing(reader: SharedReader): RuntimeScoreSharedCrossing | undefined {
  if (!reader.flag()) return;
  const beat = reader.f64();
  assertBeat(beat);
  return { beat, pass: reader.u64(), frame: reader.u64() };
}

function readResult(reader: SharedReader): RuntimeScoreSharedResult {
  const identity = reader.u64();
  const kind = reader.code(kinds);
  const code = reader.code(resultCodes);
  const runToken = reader.u64();
  const revision = reader.u64();
  const targetCommandId = reader.u64();
  const reason = reader.code(reasons);
  const crossing = readCrossing(reader);
  const effective = reader.flag() ? { frame: reader.u64(), order: reader.u32() } : undefined;
  const count = reader.u16();
  const followup = kind === 'ready' || kind === 'cancel';
  assertWire(
    identity !== 0n &&
      count <= MAX_RUNTIME_SCORE_CLIPS &&
      (code !== 'applied' || effective) &&
      (!effective || code === 'applied' || reason === 'host-fault') &&
      (!crossing || !effective || reason === 'host-fault' || crossing.frame === effective.frame) &&
      followup === (targetCommandId !== 0n) &&
      targetCommandId !== identity,
  );
  const members: RuntimeScoreSharedMember[] = [];
  for (let index = 0; index < count; index++) {
    const member = { trackKey: reader.u32(), source: readSource(reader), entryBeat: reader.f64() };
    assertBeat(member.entryBeat);
    members.push(member);
  }
  assertTrackKeys(members.map((member) => member.trackKey));
  return {
    identity,
    kind,
    code,
    runToken,
    revision,
    targetCommandId,
    crossing,
    effective,
    reason,
    members,
  };
}

export function decodeRuntimeScoreSharedResult(payload: Buffer): RuntimeScoreSharedResult {
  const reader = new SharedReader(payload);
  const result = readResult(reader);
  if (reader.offset !== payload.length) {
    assertWire(
      result.kind === 'publish' &&
        result.code === 'rejected' &&
        result.reason === 'missing-binding',
    );
    const issue = reader.code(readerIssues);
    const trackKey = reader.u32();
    const clipInstanceId = reader.u64();
    const eventKey = reader.u64();
    assertPositive(eventKey);
    assertWire(clipInstanceId === 0n || trackKey !== 0);
    result.readerDiagnostic = { issue, trackKey, clipInstanceId, eventKey };
  }
  reader.done();
  return result;
}

export function decodeRuntimeScoreSharedSnapshot(
  payload: Buffer,
  includeClipPhase = false,
): RuntimeScoreSharedSnapshot {
  const reader = new SharedReader(payload);
  const status = reader.code(readiness);
  const owner = { sessionId: reader.u64(), generation: reader.u64() };
  const acceptedRevision = reader.u64();
  const appliedRevision = reader.u64();
  const lastCommandId = reader.u64();
  const frame = reader.u64();
  const runToken = reader.u64();
  const beat = reader.f64();
  const pass = reader.u64();
  const transport = reader.code(transports);
  const scoreParticipating = reader.flag();
  const sampleRate = reader.f64();
  const ksmps = reader.u32();
  const limits = {
    candidateBytes: reader.u32(),
    events: reader.u32(),
    pendingCommands: reader.u32(),
    retainedCommandResults: reader.u32(),
    dueEventsPerBlock: reader.u32(),
    wrapsPerBlock: reader.u32(),
    voiceRecords: reader.u32(),
    terminalRecords: reader.u32(),
    retainedGenerations: reader.u32(),
    tracks: reader.u32(),
    clips: reader.u32(),
    readerEntries: reader.u32(),
    appliedRecords: reader.u32(),
  };
  assertBeat(beat);
  assertWire(
    acceptedRevision >= appliedRevision &&
      (owner.sessionId === 0n || owner.generation !== 0n) &&
      ((status !== 'ready' && status !== 'host-fault') ||
        (owner.generation !== 0n && sampleRate > 0 && ksmps > 0)) &&
      Number.isFinite(sampleRate) &&
      sampleRate >= 0 &&
      limits.candidateBytes <= MAX_RUNTIME_SCORE_BYTES &&
      limits.events <= MAX_RUNTIME_SCORE_EVENTS &&
      limits.pendingCommands <= MAX_PENDING_COMMANDS &&
      limits.retainedCommandResults <= MAX_RETAINED_RESULTS &&
      limits.tracks <= MAX_RUNTIME_SCORE_CLIPS &&
      limits.clips <= MAX_RUNTIME_SCORE_CLIPS &&
      limits.readerEntries <= MAX_RUNTIME_SCORE_EVENTS &&
      limits.appliedRecords <= MAX_RETAINED_RESULTS &&
      limits.voiceRecords <= MAX_VOICE_RECORDS &&
      limits.terminalRecords <= MAX_VOICE_RECORDS,
  );
  const tracks: RuntimeScoreSharedTrack[] = [];
  const trackCount = reader.u16();
  assertWire(trackCount <= limits.tracks);
  for (let index = 0; index < trackCount; index++) {
    const trackKey = reader.u32();
    const source = readSource(reader);
    const pending = reader.flag()
      ? { commandId: reader.u64(), source: readSource(reader), crossing: readCrossing(reader) }
      : undefined;
    if (pending) assertPositive(pending.commandId);
    const track: RuntimeScoreSharedTrack = { trackKey, source, pending };
    if (includeClipPhase && reader.flag()) {
      const phaseFrames = reader.f64();
      const cycleFrames = reader.f64();
      assertWire(
        status === 'ready' &&
          source.kind === 'clip' &&
          (transport === 'playing' || transport === 'paused') &&
          cycleFrames <= 2 ** 52 &&
          phaseFrames >= 0 &&
          phaseFrames < cycleFrames,
      );
      track.clipPhase = { phaseFrames, cycleFrames };
    }
    tracks.push(track);
  }
  assertTrackKeys(tracks.map((track) => track.trackKey));

  const resultCount = reader.u16();
  assertWire(resultCount <= limits.retainedCommandResults);
  const results: RuntimeScoreSharedResult[] = [];
  const identities = new Set<bigint>();
  for (let index = 0; index < resultCount; index++) {
    const result = readResult(reader);
    assertWire(
      result.kind !== 'publish' &&
        result.identity <= lastCommandId &&
        !identities.has(result.identity),
    );
    identities.add(result.identity);
    results.push(result);
  }
  const overflow = reader.flag();
  const recordCount = reader.u16();
  assertWire(recordCount <= limits.appliedRecords);
  const records: RuntimeScoreSharedRecord[] = [];
  let previousSequence = 0n;
  let previous: RuntimeScoreSharedResult['effective'];
  for (let index = 0; index < recordCount; index++) {
    const sequence = reader.u64();
    const result = readResult(reader);
    const effective = result.effective;
    assertWire(
      sequence > previousSequence &&
        effective &&
        (!previous ||
          effective.frame > previous.frame ||
          (effective.frame === previous.frame && effective.order > previous.order)),
    );
    previousSequence = sequence;
    previous = effective;
    const releaseCount = reader.u32();
    assertWire(
      releaseCount <= limits.voiceRecords && releaseCount * 20 <= payload.length - reader.offset,
    );
    const releases: RuntimeScoreSharedRelease[] = [];
    for (let i = 0; i < releaseCount; i++) {
      const release = {
        trackKey: reader.u32(),
        voiceHandle: reader.u64(),
        generation: reader.u64(),
      };
      assertPositive(release.voiceHandle);
      assertPositive(release.generation);
      releases.push(release);
    }
    const loopCode = reader.u8();
    assertWire(loopCode <= 2 && (loopCode !== 0) === (result.kind === 'set-loop'));
    const loop = loopCode === 1 ? { startBeat: reader.f64(), endBeat: reader.f64() } : null;
    if (loop) assertRange(loop.startBeat, loop.endBeat);
    records.push({ sequence, result, releases, ...(loopCode > 0 && { loop }) });
  }
  let retirementThroughCommandId: bigint | undefined;
  let retainedClips: RuntimeScoreSharedClipRetention[] | undefined;
  let retainedScoreReaders: RuntimeScoreSharedScoreReaderRetention[] | undefined;
  if (reader.offset !== payload.length) {
    retirementThroughCommandId = reader.u64();
    const count = reader.u16();
    assertWire(
      status === 'ready' &&
        retirementThroughCommandId <= lastCommandId &&
        count <= limits.voiceRecords + limits.tracks * 3 &&
        count * 16 <= payload.length - reader.offset,
    );
    retainedClips = [];
    for (let index = 0; index < count; index++) {
      const clip = { instanceId: reader.u64(), mediaRevision: reader.u64() };
      const prior = retainedClips[index - 1];
      assertWire(
        clip.instanceId > 0n &&
          (!prior ||
            prior.instanceId < clip.instanceId ||
            (prior.instanceId === clip.instanceId && prior.mediaRevision < clip.mediaRevision)),
      );
      retainedClips.push(clip);
    }
    if (reader.offset !== payload.length) {
      const count = reader.u16();
      assertWire(
        count <= 4 * MAX_RUNTIME_SCORE_EVENTS + MAX_VOICE_RECORDS &&
          count * 16 === payload.length - reader.offset,
      );
      retainedScoreReaders = [];
      for (let index = 0; index < count; index++) {
        const media = { mediaId: reader.u64(), mediaRevision: reader.u64() };
        assertPositive(media.mediaId);
        assertPositive(media.mediaRevision);
        const prior = retainedScoreReaders[index - 1];
        assertWire(
          !prior ||
            prior.mediaId < media.mediaId ||
            (prior.mediaId === media.mediaId && prior.mediaRevision < media.mediaRevision),
        );
        retainedScoreReaders.push(media);
      }
    }
  }
  reader.done();
  return {
    readiness: status,
    owner,
    acceptedRevision,
    appliedRevision,
    lastCommandId,
    frame,
    runToken,
    beat,
    pass,
    transport,
    scoreParticipating,
    sampleRate,
    ksmps,
    limits,
    tracks,
    results,
    overflow,
    records,
    ...(retainedClips && { retainedClips, retirementThroughCommandId }),
    ...(retainedScoreReaders && { retainedScoreReaders }),
  };
}
