import { isUtf8 } from 'node:buffer';
import { ORCHESTRA_COMMAND } from './protocol';

interface Owner {
  sessionId: bigint;
  generation: bigint;
}
export interface OrchestraRevisionFence extends Owner {
  requestId: bigint;
  desiredRevision: bigint;
  baseRevision: bigint;
  scoreRevision: bigint;
  mixerRevision: bigint;
}
export type OrchestraRevisionRequest =
  | (Owner & { kind: 'status' })
  | (OrchestraRevisionFence & { kind: 'publish' | 'cancel' | 'inspect' })
  | (OrchestraRevisionFence & {
      kind: 'prepare';
      ownerKey: bigint;
      definition: bigint;
      route: bigint;
      target: number;
      source: string;
    });

const outcomes = [
  'pending',
  'ready',
  'submitted',
  'applied',
  'unchanged',
  'cancelled',
  'superseded',
  'stale',
  'invalid',
  'unsupported',
  'capacity',
  'compile-failure',
  'preparation-failure',
  'session-ended',
  'fault',
  'gap',
] as const;
export interface OrchestraRevisionReceipt extends Owner {
  requestId: bigint;
  appliedRevision: bigint;
  frame: bigint;
  scoreRevision: bigint;
  mixerRevision: bigint;
  order: number;
  active: number;
  draining: number;
  available: number;
  programs: number;
  sourceBytes: number;
  outcome: (typeof outcomes)[number];
  detail: string;
}
export type OrchestraRevisionReply =
  | { ok: true; receipt: OrchestraRevisionReceipt }
  | { ok: false; message: string; uncertain?: true };

export function encodeOrchestraRevision(r: OrchestraRevisionRequest): Buffer {
  if (!Object.hasOwn(ORCHESTRA_COMMAND, r.kind) || !r.sessionId || !r.generation)
    throw new Error('Invalid Orchestra command or owner');
  const fields = [r.sessionId, r.generation];
  let body: Buffer | undefined;
  if (r.kind !== 'status') {
    if (!r.requestId || !r.scoreRevision || r.desiredRevision <= r.baseRevision)
      throw new Error('Invalid Orchestra fence');
    fields.push(r.requestId, r.desiredRevision, r.baseRevision, r.scoreRevision, r.mixerRevision);
  }
  if (r.kind === 'prepare') {
    if (
      !Number.isInteger(r.target) ||
      r.target < 1 ||
      r.target > 32767 ||
      !r.definition ||
      r.ownerKey !== BigInt(r.target) ||
      r.route !== r.ownerKey
    )
      throw new Error('Invalid Orchestra target or binding');
    if (!r.source || Buffer.byteLength(r.source) > 65536 || r.source.includes('\0'))
      throw new Error('Invalid Orchestra source');
    body = Buffer.from(r.source);
    if (body.toString() !== r.source) throw new Error('Invalid Orchestra Unicode');
    fields.push(r.ownerKey, r.definition, r.route);
  }
  const bytes = Buffer.alloc(1 + 8 * fields.length + (body ? 8 + body.length : 0));
  let offset = bytes.writeUInt8(1);
  for (const field of fields) offset = bytes.writeBigUInt64LE(field, offset);
  if (r.kind === 'prepare' && body) {
    offset = bytes.writeUInt32LE(r.target, offset);
    offset = bytes.writeUInt32LE(body.length, offset);
    body.copy(bytes, offset);
  }
  return bytes;
}

export function decodeOrchestraRevision(
  bytes: Buffer,
  r: OrchestraRevisionRequest,
): OrchestraRevisionReceipt {
  if (bytes.length < 86 || bytes.length > 86 + 1024 || bytes[0] !== 1)
    throw new Error('Invalid Orchestra reply length or version');
  let i = 1;
  const next = () => {
    const n = bytes.readBigUInt64LE(i);
    i += 8;
    return n;
  };
  const count = () => {
    const n = bytes.readUInt32LE(i);
    i += 4;
    return n;
  };
  const sessionId = next(),
    generation = next(),
    requestId = next(),
    appliedRevision = next(),
    frame = next(),
    scoreRevision = next(),
    mixerRevision = next();
  const order = count(),
    active = count(),
    draining = count(),
    available = count(),
    programs = count(),
    sourceBytes = count();
  const outcome = outcomes[bytes.readUInt8(i++)];
  const length = count();
  const detail = bytes.subarray(i);
  if (
    !outcome ||
    length !== detail.length ||
    detail.includes(0) ||
    !isUtf8(detail) ||
    programs > 1024 ||
    sourceBytes > 16777216
  )
    throw new Error('Invalid Orchestra receipt');
  if (
    sessionId !== r.sessionId ||
    generation !== r.generation ||
    requestId !== (r.kind === 'status' ? 0n : r.requestId) ||
    (outcome === 'applied' &&
      (r.kind === 'status' ||
        appliedRevision !== r.baseRevision + 1n ||
        scoreRevision !== r.scoreRevision ||
        mixerRevision !== r.mixerRevision))
  )
    throw new Error('Unexpected Orchestra revision');
  return {
    sessionId,
    generation,
    requestId,
    appliedRevision,
    frame,
    scoreRevision,
    mixerRevision,
    order,
    active,
    draining,
    available,
    programs,
    sourceBytes,
    outcome,
    detail: detail.toString(),
  };
}
