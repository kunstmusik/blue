import { SHARED_TRANSACTION_COMMAND as op } from './protocol';
import { encodeProjectInputBatch, type ProjectInputBatch } from './project-performance-protocol';
import {
  encodeRuntimeScoreSharedPublish,
  MAX_RUNTIME_SCORE_BYTES,
  type RuntimeScoreOwner,
  type RuntimeScoreSharedCandidate,
} from './runtime-score-protocol';
import {
  encodeMachineControlValues,
  encodeMachineResources,
  type SharedMachineResources,
  type SharedMachineControlValue,
} from './shared-machine-protocol';

export type {
  MachineAutomation,
  SharedMachineResources,
  SharedMachineControlValue,
} from './shared-machine-protocol';

export interface SharedTransactionFence {
  owner: RuntimeScoreOwner;
  command: bigint;
  epoch: bigint;
  candidate: bigint;
  expectedRun: bigint;
  projectRevision: bigint;
  orchestraRevision: bigint;
  mixerRevision: bigint;
  dependency: bigint;
}
export interface SharedInputStage extends SharedTransactionFence {
  purpose: 'live';
  input: ProjectInputBatch;
  machines: SharedMachineResources;
}
export interface SharedStage extends SharedTransactionFence {
  purpose?: 'project' | 'audition' | 'apply';
  machines?: SharedMachineResources;
  values?: readonly SharedMachineControlValue[];
  startBeat: number;
  endBeat: number;
  score: RuntimeScoreSharedCandidate;
}
const actions = ['adopt', 'cancel', 'stop-preview', 'return-project'] as const;
export type SharedDecision = SharedTransactionFence &
  (
    | { action: 'return-project'; anchorBeat: number }
    | { action: Exclude<(typeof actions)[number], 'return-project'> }
  );
const outcomes = [
  'unavailable',
  'staged',
  'queued',
  'applied',
  'rejected',
  'cancelled',
  'stale',
  'ended',
  'retired',
  'expired',
  'runtimeFault',
] as const;
const reasons = ['none', 'owner', 'dependency', 'capacity', 'unsupported', 'conflict'] as const;
const modes = ['project', 'preview', 'parked'] as const;

function frame(code: number, length: number) {
  if (length > MAX_RUNTIME_SCORE_BYTES) throw new RangeError('Shared transaction too large');
  const b = Buffer.alloc(length + 5);
  b[0] = code;
  b.writeUInt32LE(length, 1);
  b[5] = 1;
  return b;
}
function writeFence(b: Buffer, f: SharedTransactionFence) {
  let offset = 7;
  const ids = [
    f.owner.sessionId,
    f.owner.generation,
    f.command,
    f.epoch,
    f.candidate,
    f.expectedRun,
    f.projectRevision,
    f.orchestraRevision,
    f.mixerRevision,
    f.dependency,
  ];
  for (const [index, id] of ids.entries()) {
    if (typeof id !== 'bigint' || (index < 4 && id === 0n))
      throw new RangeError('Missing shared transaction identity');
    offset = b.writeBigUInt64LE(id, offset);
  }
}
export function encodeSharedStage(stage: SharedStage | SharedInputStage) {
  if (stage.purpose === 'live') {
    const { input, owner } = stage;
    if (
      !stage.candidate ||
      input.identity.session !== owner.sessionId ||
      input.identity.generation !== owner.generation ||
      input.epoch !== stage.epoch ||
      input.revision !== stage.projectRevision
    )
      throw new RangeError('Invalid private Live fence');
    const payload = encodeProjectInputBatch(input);
    const machines = encodeMachineResources(stage.machines, {
      events: input.rows.map((_, i) => ({
        key: BigInt(i + 1),
        startBeat: 0,
        endBeat: 1,
        pfields: [],
      })),
    });
    const b = frame(op.stage, 93 + payload.length + machines.length);
    writeFence(b, stage);
    b[6] = 3;
    b[87] = 2;
    b[88] = 4;
    b.writeUInt32LE(payload.length, 89);
    payload.copy(b, 93);
    const i = 93 + payload.length;
    b[i] = 3;
    b.writeUInt32LE(machines.length, i + 1);
    machines.copy(b, i + 5);
    return b;
  }
  if (stage.purpose !== undefined && !['project', 'audition', 'apply'].includes(stage.purpose))
    throw new RangeError('Invalid shared stage purpose');
  const { score, startBeat, endBeat, owner } = stage;
  const apply = stage.purpose === 'apply';
  const project = apply || stage.purpose === 'project';
  if (
    score.owner.sessionId !== owner.sessionId ||
    score.owner.generation !== owner.generation ||
    !stage.candidate ||
    (apply &&
      (score.revision !== stage.projectRevision + 1n ||
        score.clips?.length ||
        score.fixedChannels?.length ||
        score.loop ||
        score.reanchorBeat !== undefined ||
        score.trackKeys.length ||
        score.readerEntries?.length ||
        score.trackInstrumentTargets?.length ||
        score.automations.length ||
        score.events.length !== (stage.machines?.bindings.length ?? 0))) ||
    (project
      ? (!stage.machines && !stage.values?.length) ||
        score.expectedAppliedRevision !== stage.projectRevision ||
        score.revision <= stage.projectRevision
      : stage.values !== undefined ||
        !Number.isFinite(startBeat) ||
        !Number.isFinite(endBeat) ||
        startBeat < 0 ||
        endBeat <= startBeat ||
        endBeat > score.endBeat ||
        score.revision !== stage.candidate ||
        score.expectedAppliedRevision !== 0n ||
        score.fixedChannels?.length ||
        score.clips?.length ||
        score.loop ||
        score.reanchorBeat !== undefined)
  )
    throw new RangeError('Invalid staged shared playback');
  const payload = encodeRuntimeScoreSharedPublish(score).subarray(5);
  const machines = stage.machines && encodeMachineResources(stage.machines, score);
  const values = stage.values && encodeMachineControlValues(stage.values);
  const parts = [
    [2, payload],
    [3, machines],
    [5, values],
  ] as const;
  const sectionBytes = parts.reduce((size, [, part]) => size + (part ? 5 + part.length : 0), 0);
  const b = frame(op.stage, 83 + (project ? 0 : 29) + sectionBytes);
  writeFence(b, stage);
  b[6] = apply ? 2 : project ? 1 : 0;
  b[87] = (project ? 1 : 2) + (machines ? 1 : 0) + (values ? 1 : 0);
  let i = 88;
  if (!project) {
    b[i++] = 1;
    i = b.writeUInt32LE(24, i);
    i = b.writeDoubleLE(startBeat, i);
    i = b.writeDoubleLE(endBeat, i);
    i = b.writeDoubleLE(score.tailSeconds, i);
  }
  for (const [tag, part] of parts) {
    if (!part) continue;
    b[i++] = tag;
    i = b.writeUInt32LE(part.length, i);
    i += part.copy(b, i);
  }
  return b;
}
export function encodeSharedDecision(d: SharedDecision) {
  const action = actions.indexOf(d.action);
  const beat = d.action === 'return-project' ? d.anchorBeat : 0;
  if (action < 0 || action < 2 !== (d.candidate !== 0n) || !Number.isFinite(beat) || beat < 0)
    throw new RangeError('Invalid shared decision');
  const b = frame(op.decide, 90);
  b[6] = action;
  writeFence(b, d);
  b.writeDoubleLE(beat, 87);
  return b;
}
export function encodeSharedTransactionRead(owner: RuntimeScoreOwner, after: bigint) {
  if (!owner.sessionId || !owner.generation)
    throw new RangeError('Missing shared transaction owner');
  const b = frame(op.read, 25);
  b.writeBigUInt64LE(owner.sessionId, 6);
  b.writeBigUInt64LE(owner.generation, 14);
  b.writeBigUInt64LE(after, 22);
  return b;
}
const receiptBytes = 51;
export function decodeSharedReceipt(b: Buffer) {
  const outcome = outcomes[b[1]!],
    reason = reasons[b[2]!];
  if (b.length !== receiptBytes || b[0] !== 1 || !outcome || !reason)
    throw new RangeError('Invalid shared transaction receipt');
  return {
    outcome,
    reason,
    command: b.readBigUInt64LE(3),
    candidate: b.readBigUInt64LE(11),
    sequence: b.readBigUInt64LE(19),
    frame: b.readBigUInt64LE(27),
    run: b.readBigUInt64LE(35),
    projectRevision: b.readBigUInt64LE(43),
  };
}
export type SharedReceipt = ReturnType<typeof decodeSharedReceipt>;
export function decodeSharedTransactionSnapshot(b: Buffer) {
  const outcome = outcomes[b[1]!],
    mode = modes[b[34]!];
  if (
    b.length < 53 ||
    b[0] !== 1 ||
    !outcome ||
    (outcome !== 'applied' &&
      outcome !== 'stale' &&
      outcome !== 'expired' &&
      outcome !== 'unavailable') ||
    !mode
  )
    throw new RangeError('Invalid shared transaction status');
  const count = b.readUInt16LE(51),
    positionBeat = b.readDoubleLE(35);
  if (
    !Number.isFinite(positionBeat) ||
    positionBeat < 0 ||
    count > 64 ||
    b.length !== 53 + count * receiptBytes
  )
    throw new RangeError('Invalid shared transaction records');
  const receipts: SharedReceipt[] = [];
  for (let i = 53; i < b.length; i += receiptBytes) {
    const r = decodeSharedReceipt(b.subarray(i, i + receiptBytes));
    if (r.sequence <= (receipts.at(-1)?.sequence ?? 0n))
      throw new RangeError('Out of order shared receipt');
    receipts.push(r);
  }
  return {
    outcome,
    mode,
    positionBeat,
    projectRevision: b.readBigUInt64LE(2),
    pendingCandidate: b.readBigUInt64LE(10),
    run: b.readBigUInt64LE(18),
    frame: b.readBigUInt64LE(26),
    voiceCount: b.readUInt32LE(43),
    pendingCount: b.readUInt32LE(47),
    receipts,
  };
}
export type SharedTransactionSnapshot = ReturnType<typeof decodeSharedTransactionSnapshot>;
