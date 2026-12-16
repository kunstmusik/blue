import {
  CMD_RUNTIME_SCORE_CLIPS_FEEDBACK,
  CMD_RUNTIME_SCORE_CLIPS_STATUS,
  CMD_RUNTIME_SCORE_CONTROL,
  CMD_RUNTIME_SCORE_PUBLISH,
  CMD_RUNTIME_SCORE_RETIRE,
  CMD_RUNTIME_SCORE_STATUS,
  CMD_RUNTIME_SCORE_SHARED_PUBLISH,
  MAX_BATCH_AUTOMATIONS,
  MAX_BATCH_NAME_BYTES,
  encodeBatchUpdateAutomations,
  type BatchAutomationEntry,
  type BatchChannelEntry,
} from './protocol';

export const MAX_RUNTIME_SCORE_BYTES = 4 * 1024 * 1024;
export const MAX_RUNTIME_SCORE_EVENTS = 8192;
export const MAX_RUNTIME_SCORE_CLIPS = 128;
export const MAX_RUNTIME_SCORE_CLIP_BEATS = 65_536;
export const MAX_RUNTIME_SCORE_TEMPO_POINTS = 1024;
/** Maximum numeric field count in a stock Csound 7 realtime event, including p1–p3. */
export const MAX_RUNTIME_SCORE_PFIELDS = 32_767;
export const MAX_RUNTIME_SCORE_AUTOMATION_POINTS = 65_536;
export const MAX_RUNTIME_SCORE_TAIL_SECONDS = 60;

const MAX_U64 = 0xffff_ffff_ffff_ffffn;
const RESULT_BYTES = 17;
const STATUS_BYTES = 167;

export interface RuntimeScoreOwner {
  sessionId: bigint;
  generation: bigint;
}

export interface RuntimeScoreTempoPoint {
  beat: number;
  bpm: number;
  linear: boolean;
}

/** The target authored before a Track decided whether to replace it. */
export interface RuntimeScoreTrackTarget {
  /** Null means the original target cannot be resolved in this numeric session. */
  originalP1: number | null;
  assignable: boolean;
}

export interface RuntimeScoreEvent {
  key: bigint;
  startBeat: number;
  endBeat: number;
  pfields: readonly number[];
  trackTarget?: RuntimeScoreTrackTarget;
}

const clipLaunchModes = ['triggerFromStart', 'legatoFromClip', 'legatoFromProject'] as const;

/** A clip has fixed playback content and events in local beats from zero. */
export interface RuntimeScoreClip {
  instanceId: bigint;
  /** Session-local identity of the owning Track, shared by all its launch instances. */
  trackKey?: number;
  /** A single Blue file-reader event covering the cycle can seek into its source. */
  audioReader?: boolean;
  /** Omit to keep playing. A new stop revision schedules release on its launch
   * grid or, when the grid is absent, cancels an instance still in the queue. */
  stopRevision?: bigint;
  durationBeats: number;
  loop: boolean;
  events: readonly RuntimeScoreEvent[];
}

export interface RuntimeScoreCandidate {
  owner: RuntimeScoreOwner;
  revision: bigint;
  expectedAppliedRevision: bigint;
  endBeat: number;
  tailSeconds: number;
  tempo: readonly RuntimeScoreTempoPoint[];
  events: readonly RuntimeScoreEvent[];
  automations: readonly BatchAutomationEntry[];
  fixedChannels?: readonly BatchChannelEntry[];
  reanchorBeat?: number;
  /** Full desired set for a Clips-owned performance. An empty set keeps the engine available. */
  /** Presence selects launcher mode. The list replaces the full active clip set. */
  clips?: readonly RuntimeScoreClip[];
  /** Grid segments in project beats. New clips and new stops share the next grid line. */
  clipLaunchGrid?: readonly { startBeat: number; intervalBeats: number }[];
  /** Position reference captured by newly queued clips, independent of the launch grid. */
  clipLaunchMode?: (typeof clipLaunchModes)[number];
  loop?: { enabled: boolean; startBeat: number; endBeat: number };
}

export interface RuntimeScoreSharedReaderEntry {
  /** Zero identifies a Score event. */
  clipInstanceId: bigint;
  eventKey: bigint;
  mediaId: bigint;
  mediaRevision: bigint;
  renderedStart: bigint;
  renderedEnd: bigint;
  entryFrame: bigint;
}

export interface RuntimeScoreSharedCandidate extends RuntimeScoreCandidate {
  trackKeys: readonly number[];
  /** A zero row owner identifies an event from unscoped Score. */
  scoreTrackKeys: readonly number[];
  /** Authored ordinals, indexed by the existing onset-sorted Score event rows. */
  scoreOrder: readonly number[];
  readerEntries?: readonly RuntimeScoreSharedReaderEntry[];
  /** Editable sites reserved in the startup program, keyed by the owning Track. */
  trackInstrumentTargets?: readonly { trackKey: number; target: number }[];
}

interface RuntimeScoreControlIdentity {
  owner: RuntimeScoreOwner;
  commandId: bigint;
  requiredAppliedRevision: bigint;
}

export type RuntimeScoreControl = RuntimeScoreControlIdentity &
  (
    | { kind: 'play' | 'seek'; positionBeat: number }
    | { kind: 'pause' | 'resume' | 'stop' }
    | { kind: 'set-loop'; loop: { startBeat: number; endBeat: number } | null }
  );

const commandCodes = { play: 1, pause: 2, resume: 3, seek: 4, 'set-loop': 5, stop: 6 } as const;
const resultCodes = [
  'none',
  'not-seen',
  'expired',
  'deferred',
  'admitted',
  'applied',
  'rejected',
  'capacity',
  'stale-owner',
  'dependency',
  'unavailable',
] as const;
const readinessCodes = [
  'ready',
  'no-engine',
  'no-extension',
  'incompatible-extension',
  'unsupported-session',
  'unqualified',
] as const;
const transportCodes = ['stopped', 'playing', 'paused', 'draining', 'completed'] as const;

export type RuntimeScoreResultCode = (typeof resultCodes)[number];
export type RuntimeScoreReadiness = (typeof readinessCodes)[number];
export type RuntimeScoreTransportState = (typeof transportCodes)[number];

export type RuntimeScoreRejection =
  | { kind: 'missing-channel'; channel: string }
  | { kind: 'starts-per-block' | 'voice-records'; limit: number }
  | { kind: 'invalid-score' | 'invalid-transport' | 'stale-bindings' };

export interface RuntimeScoreResult {
  identity: bigint;
  code: RuntimeScoreResultCode;
  effectiveFrame: bigint;
  rejection?: RuntimeScoreRejection;
}

export interface RuntimeScoreLimits {
  candidateBytes: number;
  events: number;
  pendingCommands: number;
  retainedCommandResults: number;
  dueEventsPerBlock: number;
  wrapsPerBlock: number;
  voiceRecords: number;
  terminalRecords: number;
  retainedGenerations: number;
}

export interface RuntimeScoreStatus {
  readiness: RuntimeScoreReadiness;
  owner: RuntimeScoreOwner;
  acceptedRevision: bigint;
  appliedRevision: bigint;
  appliedFrame: bigint;
  frame: bigint;
  positionBeat: number;
  pass: bigint;
  transport: RuntimeScoreTransportState;
  lastCommandId: bigint;
  result: RuntimeScoreResult;
  sampleRate: number;
  ksmps: number;
  limits: RuntimeScoreLimits;
  failedDispatchCount: bigint;
  lastFailedTrigger: bigint;
  lastDispatchError: number;
  positionSeconds: number;
}

export interface RuntimeScoreClipsStatus {
  readiness: RuntimeScoreReadiness;
  owner: RuntimeScoreOwner;
  appliedRevision: bigint;
  frame: bigint;
  activeInstanceIds: readonly bigint[];
  /** Instances scheduled for a future boundary. Absent when all launches have settled. */
  queuedInstanceIds?: readonly bigint[];
}

export type RuntimeScoreClipFeedbackState = 'queued' | 'active';

export interface RuntimeScoreClipFeedbackRow {
  instanceId: bigint;
  state: RuntimeScoreClipFeedbackState;
  audibleRevision: bigint;
  phaseFrames: bigint;
  cycleFrames: bigint;
  stopRevision: bigint;
  stopFrame: bigint;
}

export interface RuntimeScoreClipsFeedback {
  readiness: RuntimeScoreReadiness;
  owner: RuntimeScoreOwner;
  appliedRevision: bigint;
  frame: bigint;
  rows: readonly RuntimeScoreClipFeedbackRow[];
}

function checkU64(value: bigint, allowZero = false): void {
  if (typeof value !== 'bigint' || value < (allowZero ? 0n : 1n) || value > MAX_U64) {
    throw new RangeError('Invalid Runtime Score identity');
  }
}

function isBeat(value: number): boolean {
  return Number.isFinite(value) && value >= 0;
}

function request(command: number, payloadBytes: number): Buffer {
  const buffer = Buffer.alloc(5 + payloadBytes);
  buffer.writeUInt8(command, 0);
  buffer.writeUInt32LE(payloadBytes, 1);
  return buffer;
}

function writeOwner(buffer: Buffer, owner: RuntimeScoreOwner): void {
  checkU64(owner.sessionId);
  checkU64(owner.generation);
  buffer.writeBigUInt64LE(owner.sessionId, 5);
  buffer.writeBigUInt64LE(owner.generation, 13);
}

export function encodeRuntimeScoreStatus(
  owner?: RuntimeScoreOwner,
  commandId = 0n,
  resolve?: bigint | 'abandon-unseen-command',
): Buffer {
  checkU64(commandId, true);
  if (resolve === 'abandon-unseen-command') {
    if (!owner || commandId === 0n)
      throw new RangeError('Command abandonment requires an owner and a command ID');
  } else if (resolve !== undefined) {
    checkU64(resolve);
    if (!owner || commandId !== 0n)
      throw new RangeError('Revision resolution requires an owner and no command ID');
  }
  if (!owner) {
    if (commandId !== 0n) throw new RangeError('Runtime Score command lookup requires an owner');
    return request(CMD_RUNTIME_SCORE_STATUS, 0);
  }
  const length = resolve === undefined ? 24 : resolve === 'abandon-unseen-command' ? 25 : 32;
  const buffer = request(CMD_RUNTIME_SCORE_STATUS, length);
  writeOwner(buffer, owner);
  buffer.writeBigUInt64LE(commandId, 21);
  if (typeof resolve === 'bigint') buffer.writeBigUInt64LE(resolve, 29);
  if (resolve === 'abandon-unseen-command') buffer.writeUInt8(1, 29);
  return buffer;
}

export function encodeRuntimeScoreClipsStatus(owner?: RuntimeScoreOwner): Buffer {
  const buffer = request(CMD_RUNTIME_SCORE_CLIPS_STATUS, owner ? 16 : 0);
  if (owner) writeOwner(buffer, owner);
  return buffer;
}

export function encodeRuntimeScoreClipsFeedback(owner?: RuntimeScoreOwner): Buffer {
  const buffer = request(CMD_RUNTIME_SCORE_CLIPS_FEEDBACK, owner ? 16 : 0);
  if (owner) writeOwner(buffer, owner);
  return buffer;
}
export function decodeRuntimeScoreClipsStatus(payload: Buffer): RuntimeScoreClipsStatus {
  const headerBytes = 35;
  if (payload.length < headerBytes)
    throw new RangeError('Invalid Runtime Score Clips status length');
  const readiness = readinessCodes[payload.readUInt8(0)];
  const owner = { sessionId: payload.readBigUInt64LE(1), generation: payload.readBigUInt64LE(9) };
  const appliedRevision = payload.readBigUInt64LE(17);
  const frame = payload.readBigUInt64LE(25);
  const count = payload.readUInt16LE(33);
  const activeEnd = headerBytes + count * 8;
  const hasQueue = payload.length > activeEnd;
  if (hasQueue && payload.length < activeEnd + 2) throw new RangeError('Invalid Clips queue');
  const queued = hasQueue ? payload.readUInt16LE(activeEnd) : 0;
  if (
    !readiness ||
    count + queued > MAX_RUNTIME_SCORE_CLIPS ||
    (hasQueue && !queued) ||
    payload.length !== activeEnd + (hasQueue ? 2 + queued * 8 : 0) ||
    (owner.generation === 0n && (owner.sessionId !== 0n || readiness === 'ready')) ||
    ((owner.sessionId === 0n || readiness !== 'ready') &&
      (count + queued > 0 || appliedRevision !== 0n || frame !== 0n)) ||
    (count + queued > 0 && appliedRevision === 0n)
  ) {
    throw new RangeError('Invalid Runtime Score Clips status');
  }
  const activeInstanceIds = new Set<bigint>();
  const queuedInstanceIds = new Set<bigint>();
  for (let index = 0; index < count + queued; index++) {
    const id = payload.readBigUInt64LE(headerBytes + index * 8 + (index >= count ? 2 : 0));
    if (id === 0n || activeInstanceIds.has(id) || queuedInstanceIds.has(id))
      throw new RangeError('Invalid Runtime Score clip instance identity');
    (index < count ? activeInstanceIds : queuedInstanceIds).add(id);
  }
  return {
    readiness,
    owner,
    appliedRevision,
    frame,
    activeInstanceIds: [...activeInstanceIds],
    ...(queued && { queuedInstanceIds: [...queuedInstanceIds] }),
  };
}

const clipFeedbackStates = [undefined, 'queued', 'active'] as const;

export function decodeRuntimeScoreClipsFeedback(payload: Buffer): RuntimeScoreClipsFeedback {
  const headerBytes = 35;
  const rowBytes = 49;
  if (!Buffer.isBuffer(payload) || payload.length < headerBytes) {
    throw new RangeError('Invalid Runtime Score Clips feedback length');
  }
  const readiness = readinessCodes[payload.readUInt8(0)];
  const owner = { sessionId: payload.readBigUInt64LE(1), generation: payload.readBigUInt64LE(9) };
  const appliedRevision = payload.readBigUInt64LE(17);
  const frame = payload.readBigUInt64LE(25);
  const rowCount = payload.readUInt16LE(33);
  if (
    !readiness ||
    rowCount > MAX_RUNTIME_SCORE_CLIPS ||
    payload.length !== headerBytes + rowCount * rowBytes ||
    (owner.generation === 0n && (owner.sessionId !== 0n || readiness === 'ready')) ||
    ((owner.sessionId === 0n || readiness !== 'ready') &&
      (rowCount > 0 || appliedRevision !== 0n || frame !== 0n)) ||
    (rowCount > 0 && appliedRevision === 0n)
  ) {
    throw new RangeError('Invalid Runtime Score Clips feedback');
  }
  const seenIds = new Set<bigint>();
  const rows: RuntimeScoreClipFeedbackRow[] = [];
  for (let index = 0; index < rowCount; index++) {
    const offset = headerBytes + index * rowBytes;
    const instanceId = payload.readBigUInt64LE(offset);
    const state = clipFeedbackStates[payload.readUInt8(offset + 8)];
    const audibleRevision = payload.readBigUInt64LE(offset + 9);
    const phaseFrames = payload.readBigUInt64LE(offset + 17);
    const cycleFrames = payload.readBigUInt64LE(offset + 25);
    const stopRevision = payload.readBigUInt64LE(offset + 33);
    const stopFrame = payload.readBigUInt64LE(offset + 41);
    if (instanceId === 0n || seenIds.has(instanceId) || !state) {
      throw new RangeError('Invalid Runtime Score clip feedback row');
    }
    if (state === 'queued') {
      if (
        audibleRevision !== 0n ||
        phaseFrames !== 0n ||
        cycleFrames !== 0n ||
        stopRevision !== 0n ||
        stopFrame !== 0n
      ) {
        throw new RangeError('Invalid queued Runtime Score clip feedback row');
      }
    } else if (
      audibleRevision === 0n ||
      audibleRevision > appliedRevision ||
      cycleFrames === 0n ||
      phaseFrames >= cycleFrames ||
      (stopRevision === 0n) !== (stopFrame === 0n) ||
      (stopRevision > 0n && stopRevision > appliedRevision)
    ) {
      throw new RangeError('Invalid active Runtime Score clip feedback row');
    }
    seenIds.add(instanceId);
    rows.push({
      instanceId,
      state,
      audibleRevision,
      phaseFrames,
      cycleFrames,
      stopRevision,
      stopFrame,
    });
  }
  return {
    readiness,
    owner,
    appliedRevision,
    frame,
    rows,
  };
}

export function encodeRuntimeScoreRetire(owner: RuntimeScoreOwner): Buffer {
  const buffer = request(CMD_RUNTIME_SCORE_RETIRE, 16);
  writeOwner(buffer, owner);
  return buffer;
}

export function encodeRuntimeScoreControl(control: RuntimeScoreControl): Buffer {
  const code = commandCodes[control.kind];
  if (!Number.isInteger(code)) throw new RangeError('Unknown Runtime Score control');
  const withPosition = control.kind === 'play' || control.kind === 'seek';
  const loop = control.kind === 'set-loop' ? control.loop : null;
  const extraBytes = withPosition ? 8 : control.kind === 'set-loop' ? (loop ? 17 : 1) : 0;
  const buffer = request(CMD_RUNTIME_SCORE_CONTROL, 33 + extraBytes);
  checkU64(control.commandId);
  checkU64(control.requiredAppliedRevision, true);
  writeOwner(buffer, control.owner);
  buffer.writeBigUInt64LE(control.commandId, 21);
  buffer.writeBigUInt64LE(control.requiredAppliedRevision, 29);
  buffer.writeUInt8(code, 37);
  if (withPosition) {
    if (!isBeat(control.positionBeat)) throw new RangeError('Invalid Runtime Score position');
    buffer.writeDoubleLE(control.positionBeat, 38);
  }
  if (control.kind === 'set-loop') {
    if (
      loop &&
      (!isBeat(loop.startBeat) || !isBeat(loop.endBeat) || loop.endBeat <= loop.startBeat)
    ) {
      throw new RangeError('Invalid Runtime Score loop range');
    }
    buffer.writeUInt8(loop ? 1 : 0, 38);
    if (loop) {
      buffer.writeDoubleLE(loop.startBeat, 39);
      buffer.writeDoubleLE(loop.endBeat, 47);
    }
  }
  return buffer;
}

function encodeRuntimeScoreAutomations(automations: readonly BatchAutomationEntry[]): Buffer {
  let pointCount = 0;
  if (automations.length > MAX_BATCH_AUTOMATIONS)
    throw new RangeError('Too many Runtime Score automations');
  for (const entry of automations) {
    const name = Buffer.from(entry.name, 'utf8');
    pointCount += entry.points.length;
    if (
      name.length > MAX_BATCH_NAME_BYTES ||
      name.toString('utf8') !== entry.name ||
      entry.resolutionDecimal.length > 256 ||
      pointCount > MAX_RUNTIME_SCORE_AUTOMATION_POINTS ||
      typeof entry.enabled !== 'boolean'
    ) {
      throw new RangeError('Invalid Runtime Score automation limits or flags');
    }
    let previousBeat = -1;
    for (const point of entry.points) {
      if (!isBeat(point.time) || point.time <= previousBeat)
        throw new RangeError('Invalid Runtime Score automation timing');
      previousBeat = point.time;
    }
  }
  return automations.length > 0
    ? encodeBatchUpdateAutomations(automations).subarray(5)
    : Buffer.alloc(2);
}

function runtimeScoreEventBytes(events: readonly RuntimeScoreEvent[], endBeat = Infinity): number {
  const keys = new Set<bigint>();
  let eventBytes = 0;
  let previousBeat = -1;
  for (const event of events) {
    checkU64(event.key);
    if (
      keys.has(event.key) ||
      !isBeat(event.startBeat) ||
      !isBeat(event.endBeat) ||
      event.startBeat < previousBeat ||
      event.endBeat <= event.startBeat ||
      event.endBeat > endBeat
    ) {
      throw new RangeError('Invalid Runtime Score event identity or timing');
    }
    const fields = event.pfields;
    if (
      fields.length < 3 ||
      fields.length > MAX_RUNTIME_SCORE_PFIELDS ||
      fields[0] <= 0 ||
      fields[1] < 0 ||
      fields[2] <= 0
    ) {
      throw new RangeError('Invalid Runtime Score p-fields');
    }
    for (const field of fields) {
      if (!Number.isFinite(field)) throw new RangeError('Invalid Runtime Score p-field');
    }
    keys.add(event.key);
    previousBeat = event.startBeat;
    eventBytes += (fields.length > 0xff ? 27 : 25) + 8 * fields.length;
    if (eventBytes > MAX_RUNTIME_SCORE_BYTES)
      throw new RangeError('Runtime Score events exceed the wire byte limit');
  }
  return eventBytes;
}

function writeRuntimeScoreEvents(
  buffer: Buffer,
  offset: number,
  events: readonly RuntimeScoreEvent[],
): number {
  for (const event of events) {
    offset = buffer.writeBigUInt64LE(event.key, offset);
    offset = buffer.writeDoubleLE(event.startBeat, offset);
    offset = buffer.writeDoubleLE(event.endBeat, offset);
    if (event.pfields.length > 0xff) {
      offset = buffer.writeUInt8(0, offset);
      offset = buffer.writeUInt16LE(event.pfields.length, offset);
    } else {
      offset = buffer.writeUInt8(event.pfields.length, offset);
    }
    for (const field of event.pfields) offset = buffer.writeDoubleLE(field, offset);
  }
  return offset;
}

function encodeRuntimeScoreCandidate(candidate: RuntimeScoreCandidate, shared: boolean): Buffer {
  checkU64(candidate.revision);
  checkU64(candidate.expectedAppliedRevision, true);
  if (
    candidate.expectedAppliedRevision >= candidate.revision ||
    !isBeat(candidate.endBeat) ||
    !isBeat(candidate.tailSeconds) ||
    candidate.tailSeconds > MAX_RUNTIME_SCORE_TAIL_SECONDS ||
    candidate.tempo.length === 0 ||
    candidate.tempo.length > MAX_RUNTIME_SCORE_TEMPO_POINTS ||
    candidate.events.length > MAX_RUNTIME_SCORE_EVENTS
  ) {
    throw new RangeError('Invalid Runtime Score revision, timing or counts');
  }
  let previousBeat = -1;
  for (const point of candidate.tempo) {
    if (
      !isBeat(point.beat) ||
      point.beat <= previousBeat ||
      (previousBeat < 0 && point.beat !== 0) ||
      !Number.isFinite(point.bpm) ||
      point.bpm <= 0 ||
      typeof point.linear !== 'boolean'
    ) {
      throw new RangeError('Invalid Runtime Score tempo');
    }
    previousBeat = point.beat;
  }
  const clips = candidate.clips ?? (shared && candidate.clipLaunchGrid ? [] : undefined);
  const grid = candidate.clipLaunchGrid ?? [];
  const positioned =
    (shared && clips !== undefined) ||
    candidate.clipLaunchMode !== undefined ||
    !!clips?.some((clip) => clip.trackKey !== undefined || clip.audioReader);
  const mode = clipLaunchModes.indexOf(
    candidate.clipLaunchMode === undefined ? 'triggerFromStart' : candidate.clipLaunchMode,
  );
  if (positioned && (!clips || mode < 0)) throw new RangeError('Invalid clip launch mode');
  const scheduled = !!grid.length || !!clips?.some((clip) => clip.stopRevision !== undefined);
  if (
    (candidate.clipLaunchGrid !== undefined && !clips) ||
    grid.length > MAX_RUNTIME_SCORE_TEMPO_POINTS ||
    grid.some(
      (point, i) =>
        !isBeat(point.startBeat) ||
        !Number.isFinite(point.intervalBeats) ||
        point.intervalBeats <= 0 ||
        (i === 0 ? point.startBeat !== 0 : point.startBeat <= grid[i - 1]!.startBeat),
    )
  )
    throw new RangeError('Invalid clip launch grid');
  let clipBytes = 0;
  if (clips !== undefined) {
    if (
      clips.length > MAX_RUNTIME_SCORE_CLIPS ||
      (!shared &&
        (candidate.events.length ||
          candidate.automations.length ||
          candidate.tempo.length !== 1 ||
          candidate.tempo[0]?.linear ||
          candidate.endBeat !== 0 ||
          candidate.tailSeconds !== 0 ||
          candidate.loop ||
          candidate.reanchorBeat !== undefined))
    ) {
      throw new RangeError('Invalid Runtime Score Clips performance');
    }
    const ids = new Set<bigint>();
    let eventCount = candidate.events.length;
    clipBytes = 2 + (positioned ? 1 : 0) + (scheduled ? 2 + grid.length * 16 : 0);
    for (const clip of clips) {
      checkU64(clip.instanceId);
      if (
        positioned &&
        (!Number.isInteger(clip.trackKey) || !(clip.trackKey! > 0 && clip.trackKey! <= 0xffffffff))
      )
        throw new RangeError('Invalid clip Track key');
      if (
        (clip.audioReader !== undefined && typeof clip.audioReader !== 'boolean') ||
        (clip.audioReader &&
          (clip.events.length !== 1 ||
            clip.events[0]!.startBeat !== 0 ||
            clip.events[0]!.endBeat !== clip.durationBeats))
      )
        throw new RangeError('Invalid clip audio reader');
      if (clip.stopRevision !== undefined) {
        checkU64(clip.stopRevision);
        if (shared || clip.stopRevision > candidate.revision)
          throw new RangeError('Invalid clip stop revision');
      }
      eventCount += clip.events.length;
      if (
        ids.has(clip.instanceId) ||
        !isBeat(clip.durationBeats) ||
        clip.durationBeats <= 0 ||
        clip.durationBeats > MAX_RUNTIME_SCORE_CLIP_BEATS ||
        typeof clip.loop !== 'boolean' ||
        eventCount > MAX_RUNTIME_SCORE_EVENTS
      ) {
        throw new RangeError('Invalid Runtime Score clip identity, timing or counts');
      }
      ids.add(clip.instanceId);
      clipBytes +=
        (scheduled ? 29 : 21) +
        (positioned ? 4 : 0) +
        runtimeScoreEventBytes(clip.events, clip.durationBeats);
      if (clipBytes > MAX_RUNTIME_SCORE_BYTES)
        throw new RangeError('Runtime Score clips exceed the wire byte limit');
    }
  }
  const eventBytes = runtimeScoreEventBytes(candidate.events);
  const automations = encodeRuntimeScoreAutomations(candidate.automations);
  const loop = candidate.loop;
  if (
    loop &&
    (typeof loop.enabled !== 'boolean' ||
      !isBeat(loop.startBeat) ||
      !isBeat(loop.endBeat) ||
      (loop.enabled ? loop.endBeat <= loop.startBeat : loop.startBeat !== 0 || loop.endBeat !== 0))
  ) {
    throw new RangeError('Invalid Runtime Score candidate loop');
  }
  const fixed = candidate.fixedChannels ?? [];
  if (fixed.length > 4096) throw new RangeError('Too many Runtime Score fixed channels');
  const names = new Set(candidate.automations.map((entry) => entry.name));
  let fixedBytes = fixed.length ? 4 : 0;
  const fixedNames = fixed.map(({ name, value }) => {
    const bytes = Buffer.from(name, 'utf8');
    if (
      bytes.length === 0 ||
      bytes.length > MAX_BATCH_NAME_BYTES ||
      bytes.includes(0) ||
      bytes.toString('utf8') !== name ||
      names.has(name) ||
      !Number.isFinite(value)
    ) {
      throw new RangeError('Invalid or duplicate Runtime Score fixed channel');
    }
    names.add(name);
    fixedBytes += 1 + bytes.length + 8;
    return bytes;
  });
  const reanchor = candidate.reanchorBeat;
  if (
    reanchor !== undefined &&
    (!isBeat(reanchor) || reanchor > candidate.endBeat || loop?.enabled)
  ) {
    throw new RangeError('Invalid Runtime Score reanchor');
  }
  const flags =
    (loop ? (loop.enabled ? 1 : 2) : 0) |
    (fixed.length ? 4 : 0) |
    (reanchor !== undefined ? 8 : 0) |
    (clips !== undefined ? 16 : 0) |
    (scheduled ? 32 : 0) |
    (positioned ? 64 : 0);
  const extraBytes =
    (flags ? 1 : 0) +
    (loop?.enabled ? 16 : 0) +
    fixedBytes +
    (reanchor !== undefined ? 8 : 0) +
    clipBytes;
  const payloadBytes =
    56 + extraBytes + candidate.tempo.length * 17 + eventBytes + automations.length;
  if (payloadBytes > MAX_RUNTIME_SCORE_BYTES)
    throw new RangeError('Runtime Score candidate exceeds the wire byte limit');
  const buffer = request(CMD_RUNTIME_SCORE_PUBLISH, payloadBytes);
  writeOwner(buffer, candidate.owner);
  let offset = buffer.writeBigUInt64LE(candidate.revision, 21);
  offset = buffer.writeBigUInt64LE(candidate.expectedAppliedRevision, offset);
  offset = buffer.writeDoubleLE(candidate.endBeat, offset);
  offset = buffer.writeDoubleLE(candidate.tailSeconds, offset);
  offset = buffer.writeUInt32LE(candidate.tempo.length, offset);
  offset = buffer.writeUInt32LE(candidate.events.length, offset);
  for (const point of candidate.tempo) {
    offset = buffer.writeDoubleLE(point.beat, offset);
    offset = buffer.writeDoubleLE(point.bpm, offset);
    offset = buffer.writeUInt8(point.linear ? 1 : 0, offset);
  }
  offset = writeRuntimeScoreEvents(buffer, offset, candidate.events);
  offset += automations.copy(buffer, offset);
  if (flags) offset = buffer.writeUInt8(flags, offset);
  if (loop?.enabled) {
    offset = buffer.writeDoubleLE(loop.startBeat, offset);
    offset = buffer.writeDoubleLE(loop.endBeat, offset);
  }
  if (fixed.length) {
    offset = buffer.writeUInt32LE(fixed.length, offset);
    for (const [i, name] of fixedNames.entries()) {
      offset = buffer.writeUInt8(name.length, offset);
      offset += name.copy(buffer, offset);
      offset = buffer.writeDoubleLE(fixed[i]!.value, offset);
    }
  }
  if (reanchor !== undefined) offset = buffer.writeDoubleLE(reanchor, offset);
  if (clips !== undefined) {
    if (positioned) offset = buffer.writeUInt8(mode, offset);
    offset = buffer.writeUInt16LE(clips.length, offset);
    for (const clip of clips) {
      offset = buffer.writeBigUInt64LE(clip.instanceId, offset);
      offset = buffer.writeDoubleLE(clip.durationBeats, offset);
      offset = buffer.writeUInt8((clip.loop ? 1 : 0) | (clip.audioReader ? 2 : 0), offset);
      if (positioned) offset = buffer.writeUInt32LE(clip.trackKey!, offset);
      if (scheduled) offset = buffer.writeBigUInt64LE(clip.stopRevision ?? 0n, offset);
      offset = buffer.writeUInt32LE(clip.events.length, offset);
      offset = writeRuntimeScoreEvents(buffer, offset, clip.events);
    }
    if (scheduled) {
      offset = buffer.writeUInt16LE(grid.length, offset);
      for (const point of grid) {
        offset = buffer.writeDoubleLE(point.startBeat, offset);
        offset = buffer.writeDoubleLE(point.intervalBeats, offset);
      }
    }
  }
  return buffer;
}

function readResult(payload: Buffer, offset: number, baseLength: number): RuntimeScoreResult {
  const identity = payload.readBigUInt64LE(offset);
  const code = resultCodes[payload.readUInt8(offset + 8)];
  const effectiveFrame = payload.readBigUInt64LE(offset + 9);
  if (
    !code ||
    (code === 'none' && identity !== 0n) ||
    (code !== 'applied' && effectiveFrame !== 0n)
  ) {
    throw new RangeError('Invalid Runtime Score result');
  }
  const result = { identity, code, effectiveFrame };
  if (payload.length === baseLength) return result;
  if (code !== 'rejected') throw new RangeError('Unexpected Runtime Score rejection cause');
  const suffix = payload.subarray(baseLength);
  const kind = suffix[0];
  if (kind === 1 && suffix.length >= 3 && suffix.length <= 65 && suffix[1] === suffix.length - 2) {
    const name = suffix.subarray(2);
    const channel = name.toString('utf8');
    if (!name.includes(0) && Buffer.from(channel).equals(name))
      return { ...result, rejection: { kind: 'missing-channel', channel } };
  } else if ((kind === 2 || kind === 3) && suffix.length === 5) {
    const limit = suffix.readUInt32LE(1);
    if (limit)
      return {
        ...result,
        rejection: { kind: kind === 2 ? 'starts-per-block' : 'voice-records', limit },
      };
  } else if (suffix.length === 1) {
    const reasons = { 4: 'invalid-score', 5: 'invalid-transport', 6: 'stale-bindings' } as const;
    if (kind === 4 || kind === 5 || kind === 6)
      return { ...result, rejection: { kind: reasons[kind] } };
  }
  throw new RangeError('Invalid Runtime Score rejection cause');
}

export function encodeRuntimeScorePublish(candidate: RuntimeScoreCandidate): Buffer {
  return encodeRuntimeScoreCandidate(candidate, false);
}

function encodeSharedTrackTargets(candidate: RuntimeScoreSharedCandidate, tracks: Set<number>) {
  const bindings = candidate.trackInstrumentTargets ?? [];
  const keys = new Set<number>();
  const addresses = new Set<number>();
  for (const { trackKey, target } of bindings) {
    if (
      !tracks.has(trackKey) ||
      keys.has(trackKey) ||
      addresses.has(target) ||
      !Number.isInteger(target) ||
      target <= 0 ||
      target > 32767
    )
      throw new RangeError('Invalid shared Score Track instrument reservation');
    keys.add(trackKey);
    addresses.add(target);
  }

  const events: { clip: bigint; key: bigint; originalP1: number; assignable: boolean }[] = [];
  const readers = new Set(
    (candidate.readerEntries ?? []).map(
      ({ clipInstanceId, eventKey }) => clipInstanceId + ':' + eventKey,
    ),
  );
  const add = (event: RuntimeScoreEvent, trackKey: number, clip = 0n, audioReader = false) => {
    const target = event.trackTarget;
    if (!target) return;
    const originalP1 = target.originalP1 ?? 0;
    if (
      !keys.has(trackKey) ||
      audioReader ||
      readers.has(clip + ':' + event.key) ||
      typeof target.assignable !== 'boolean' ||
      !Number.isFinite(originalP1) ||
      (target.originalP1 !== null && (originalP1 < 1 || originalP1 >= 32768))
    )
      throw new RangeError('Invalid shared Score Track target');
    events.push({ clip, key: event.key, originalP1, assignable: target.assignable });
  };
  candidate.events.forEach((event, index) => add(event, candidate.scoreTrackKeys[index]!));
  for (const clip of candidate.clips ?? [])
    for (const event of clip.events) add(event, clip.trackKey!, clip.instanceId, clip.audioReader);
  if (bindings.length === 0) return Buffer.alloc(0);
  if (events.length > MAX_RUNTIME_SCORE_EVENTS)
    throw new RangeError('Too many shared Score Track target events');
  const bytes = Buffer.alloc(5 + bindings.length * 8 + events.length * 25);
  let offset = bytes.writeUInt8(1);
  offset = bytes.writeUInt16LE(bindings.length, offset);
  for (const { trackKey, target } of bindings) {
    offset = bytes.writeUInt32LE(trackKey, offset);
    offset = bytes.writeUInt32LE(target, offset);
  }
  offset = bytes.writeUInt16LE(events.length, offset);
  for (const { clip, key, originalP1, assignable } of events) {
    offset = bytes.writeBigUInt64LE(clip, offset);
    offset = bytes.writeBigUInt64LE(key, offset);
    offset = bytes.writeDoubleLE(originalP1, offset);
    offset = bytes.writeUInt8(assignable ? 1 : 0, offset);
  }
  return bytes;
}

export function encodeRuntimeScoreSharedPublish(candidate: RuntimeScoreSharedCandidate): Buffer {
  if (
    candidate.trackKeys.length > MAX_RUNTIME_SCORE_CLIPS ||
    candidate.events.length > MAX_RUNTIME_SCORE_EVENTS ||
    (candidate.clips?.length ?? 0) > MAX_RUNTIME_SCORE_CLIPS ||
    candidate.scoreTrackKeys.length !== candidate.events.length ||
    candidate.scoreOrder.length !== candidate.events.length
  ) {
    throw new RangeError('Invalid shared Score counts');
  }
  const tracks = new Set(candidate.trackKeys);
  if (
    tracks.size !== candidate.trackKeys.length ||
    candidate.trackKeys.some((key) => !Number.isInteger(key) || key <= 0 || key > 0xffffffff) ||
    new Set(candidate.scoreOrder).size !== candidate.events.length ||
    candidate.scoreTrackKeys.some((key) => key !== 0 && !tracks.has(key)) ||
    candidate.scoreOrder.some(
      (order) => !Number.isInteger(order) || order < 0 || order > 0xffffffff,
    ) ||
    candidate.clips?.some((clip) => !tracks.has(clip.trackKey!))
  ) {
    throw new RangeError('Invalid shared Score Track ownership');
  }

  const trackTargets = encodeSharedTrackTargets(candidate, tracks);
  const body = encodeRuntimeScoreCandidate(candidate, true).subarray(5);
  const readers = candidate.readerEntries ?? [];
  const payloadBytes =
    4 +
    body.length +
    2 +
    tracks.size * 4 +
    candidate.events.length * 8 +
    2 +
    readers.length * 56 +
    trackTargets.length;
  if (readers.length > MAX_RUNTIME_SCORE_EVENTS || payloadBytes > MAX_RUNTIME_SCORE_BYTES)
    throw new RangeError('Shared Score candidate exceeds its wire limits');

  const readerKeys = new Map<bigint, Set<bigint>>();
  if (readers.length > 0) {
    readerKeys.set(0n, new Set(candidate.events.map((event) => event.key)));
    for (const clip of candidate.clips ?? []) {
      if (clip.audioReader) readerKeys.set(clip.instanceId, new Set([clip.events[0]!.key]));
    }
  }

  const buffer = request(CMD_RUNTIME_SCORE_SHARED_PUBLISH, payloadBytes);
  let offset = buffer.writeUInt32LE(body.length, 5);
  offset += body.copy(buffer, offset);
  offset = buffer.writeUInt16LE(tracks.size, offset);
  for (const key of tracks) offset = buffer.writeUInt32LE(key, offset);
  for (const [index, key] of candidate.scoreTrackKeys.entries()) {
    offset = buffer.writeUInt32LE(key, offset);
    offset = buffer.writeUInt32LE(candidate.scoreOrder[index]!, offset);
  }
  offset = buffer.writeUInt16LE(readers.length, offset);
  for (const reader of readers) {
    if (
      !readerKeys.get(reader.clipInstanceId)?.delete(reader.eventKey) ||
      reader.entryFrame < reader.renderedStart ||
      reader.entryFrame >= reader.renderedEnd
    ) {
      throw new RangeError('Invalid shared Score reader entry');
    }
    for (const value of [
      reader.clipInstanceId,
      reader.eventKey,
      reader.mediaId,
      reader.mediaRevision,
      reader.renderedStart,
      reader.renderedEnd,
      reader.entryFrame,
    ]) {
      checkU64(value, true);
      offset = buffer.writeBigUInt64LE(value, offset);
    }
    checkU64(reader.mediaId);
    checkU64(reader.mediaRevision);
  }
  trackTargets.copy(buffer, offset);
  return buffer;
}

export function decodeRuntimeScoreResult(payload: Buffer): RuntimeScoreResult {
  if (payload.length < RESULT_BYTES) throw new RangeError('Invalid Runtime Score result length');
  const result = readResult(payload, 0, RESULT_BYTES);
  if (result.code === 'none') throw new RangeError('Runtime Score mutation has no result');
  return result;
}

export function decodeRuntimeScoreStatus(payload: Buffer): RuntimeScoreStatus {
  if (payload.length < STATUS_BYTES) throw new RangeError('Invalid Runtime Score status length');
  const readiness = readinessCodes[payload.readUInt8(0)];
  const owner = { sessionId: payload.readBigUInt64LE(1), generation: payload.readBigUInt64LE(9) };
  const acceptedRevision = payload.readBigUInt64LE(17);
  const appliedRevision = payload.readBigUInt64LE(25);
  const appliedFrame = payload.readBigUInt64LE(33);
  const frame = payload.readBigUInt64LE(41);
  const positionBeat = payload.readDoubleLE(49);
  const pass = payload.readBigUInt64LE(57);
  const transport = transportCodes[payload.readUInt8(65)];
  const lastCommandId = payload.readBigUInt64LE(66);
  const result = readResult(payload, 74, STATUS_BYTES);
  const sampleRate = payload.readDoubleLE(91);
  const ksmps = payload.readUInt32LE(99);
  if (
    !readiness ||
    !transport ||
    !isBeat(positionBeat) ||
    !isBeat(sampleRate) ||
    (sampleRate === 0) !== (ksmps === 0) ||
    appliedRevision > acceptedRevision ||
    appliedFrame > frame ||
    result.effectiveFrame > frame ||
    (owner.generation === 0n && (owner.sessionId !== 0n || readiness === 'ready')) ||
    (owner.sessionId === 0n && (acceptedRevision !== 0n || lastCommandId !== 0n))
  ) {
    throw new RangeError('Invalid Runtime Score status');
  }
  const limits = {
    candidateBytes: payload.readUInt32LE(103),
    events: payload.readUInt32LE(107),
    pendingCommands: payload.readUInt32LE(111),
    retainedCommandResults: payload.readUInt32LE(115),
    dueEventsPerBlock: payload.readUInt32LE(119),
    wrapsPerBlock: payload.readUInt32LE(123),
    voiceRecords: payload.readUInt32LE(127),
    terminalRecords: payload.readUInt32LE(131),
    retainedGenerations: payload.readUInt32LE(135),
  };
  const failedDispatchCount = payload.readBigUInt64LE(139);
  const lastFailedTrigger = payload.readBigUInt64LE(147);
  const lastDispatchError = payload.readInt32LE(155);
  const positionSeconds = payload.readDoubleLE(159);
  if (!isBeat(positionSeconds)) throw new RangeError('Invalid Runtime Score elapsed position');
  return {
    readiness,
    owner,
    acceptedRevision,
    appliedRevision,
    appliedFrame,
    frame,
    positionBeat,
    pass,
    transport,
    lastCommandId,
    result,
    sampleRate,
    ksmps,
    limits,
    failedDispatchCount,
    lastFailedTrigger,
    lastDispatchError,
    positionSeconds,
  };
}
