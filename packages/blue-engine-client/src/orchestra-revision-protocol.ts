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
/**
 * An atomic change to a source site reserved at audio startup. Owner keys
 * represent assignment incarnations. The route identifies the reserved site.
 */
export type OrchestraRevisionOperation =
  | { kind: 'withdraw'; target: number; ownerKey: bigint }
  | {
      kind: 'install';
      target: number;
      ownerKey: bigint;
      /** Zero identifies a vacant site. A nonzero value fences the displaced owner. */
      expectedOwnerKey: bigint;
      definition: bigint;
      route: bigint;
      source: string;
    };

export type OrchestraRevisionRequest =
  | (Owner & { kind: 'status'; initializationAfter?: bigint })
  | (OrchestraRevisionFence & {
      kind: 'prepare';
      operations: readonly OrchestraRevisionOperation[];
    })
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
// The native compiler accounts for every attempted source and its generated
// wrapper within this session budget. A request can carry at most one body.
const MAX_COMPILED_SOURCE_BYTES = 16 * 1024 * 1024;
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
  /** The first initialization rollback after the requested sequence, if any. */
  initializationFailure?: {
    sequence: bigint;
    requestId: bigint;
    target: number;
    frame: bigint;
  };
}
export type OrchestraRevisionReply =
  | { ok: true; receipt: OrchestraRevisionReceipt }
  | { ok: false; message: string; uncertain?: true };

function encodeSource(source: string): Buffer {
  if (!source || source.includes('\0')) throw new Error('Invalid Orchestra source');
  if (Buffer.byteLength(source, 'utf8') > MAX_COMPILED_SOURCE_BYTES)
    throw new Error('The instrument body exceeds the 16 MiB live Orchestra compiler budget');
  const bytes = Buffer.from(source);
  if (bytes.toString() !== source) throw new Error('Invalid Orchestra Unicode');
  return bytes;
}

function encodeOperations(operations: readonly OrchestraRevisionOperation[]): Buffer {
  if (operations.length < 1 || operations.length > 2)
    throw new Error('Invalid Orchestra operation count');
  if (operations.length === 2) {
    const [from, to] = operations;
    if (
      from?.kind !== 'withdraw' ||
      to?.kind !== 'install' ||
      from.ownerKey !== to.ownerKey ||
      from.target === to.target ||
      to.expectedOwnerKey !== 0n
    )
      throw new Error('Invalid Orchestra renumber');
  }
  const rows = operations.map((operation) => {
    if (
      !Number.isInteger(operation.target) ||
      operation.target < 1 ||
      operation.target > 32767 ||
      !operation.ownerKey
    )
      throw new Error('Invalid Orchestra target or owner');
    if (operation.kind !== 'withdraw' && operation.kind !== 'install')
      throw new Error('Unknown Orchestra operation');
    const source = operation.kind === 'install' ? encodeSource(operation.source) : undefined;
    const row = Buffer.alloc(13 + (source ? 28 + source.length : 0));
    row.writeUInt8(operation.kind === 'withdraw' ? 1 : 0);
    row.writeUInt32LE(operation.target, 1);
    row.writeBigUInt64LE(operation.ownerKey, 5);
    if (operation.kind === 'install' && source) {
      if (!operation.definition || operation.route !== BigInt(operation.target))
        throw new Error('Invalid Orchestra source definition or route');
      row.writeBigUInt64LE(operation.expectedOwnerKey, 13);
      row.writeBigUInt64LE(operation.definition, 21);
      row.writeBigUInt64LE(operation.route, 29);
      row.writeUInt32LE(source.length, 37);
      source.copy(row, 41);
    }
    return row;
  });
  return Buffer.concat([Buffer.of(operations.length), ...rows]);
}

export function encodeOrchestraRevision(r: OrchestraRevisionRequest): Buffer {
  if (!Object.hasOwn(ORCHESTRA_COMMAND, r.kind) || !r.sessionId || !r.generation)
    throw new Error('Invalid Orchestra command or owner');
  const fields = [r.sessionId, r.generation];
  if (r.kind === 'status' && r.initializationAfter !== undefined) {
    const bytes = Buffer.alloc(25);
    let offset = bytes.writeUInt8(2);
    for (const field of [...fields, r.initializationAfter])
      offset = bytes.writeBigUInt64LE(field, offset);
    return bytes;
  }
  let body: Buffer | undefined;
  if (r.kind !== 'status') {
    if (!r.requestId || !r.scoreRevision || r.desiredRevision <= r.baseRevision)
      throw new Error('Invalid Orchestra fence');
    fields.push(r.requestId, r.desiredRevision, r.baseRevision, r.scoreRevision, r.mixerRevision);
  }
  if (r.kind === 'prepare' && 'operations' in r) {
    body = encodeOperations(r.operations);
    const bytes = Buffer.alloc(1 + 8 * fields.length + body.length);
    let offset = bytes.writeUInt8(2);
    for (const field of fields) offset = bytes.writeBigUInt64LE(field, offset);
    body.copy(bytes, offset);
    return bytes;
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
    body = encodeSource(r.source);
    fields.push(r.ownerKey, r.definition, r.route);
  }
  const bytes = Buffer.alloc(1 + 8 * fields.length + (body ? 8 + body.length : 0));
  let offset = bytes.writeUInt8(1);
  for (const field of fields) offset = bytes.writeBigUInt64LE(field, offset);
  if (r.kind === 'prepare' && 'source' in r && body) {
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
  const after = r.kind === 'status' ? r.initializationAfter : undefined;
  const extended = after !== undefined;
  if (
    bytes.length < 86 + Number(extended) ||
    bytes.length > 86 + 1024 + (extended ? 29 : 0) ||
    bytes[0] !== (extended ? 2 : 1)
  )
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
  const detail = bytes.subarray(i, i + length);
  i += length;
  if (
    !outcome ||
    length !== detail.length ||
    length > 1024 ||
    (!extended && i !== bytes.length) ||
    detail.includes(0) ||
    !isUtf8(detail) ||
    programs > 1024 ||
    sourceBytes > MAX_COMPILED_SOURCE_BYTES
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
  let initializationFailure: OrchestraRevisionReceipt['initializationFailure'];
  if (extended) {
    const hasFailure = bytes[i++];
    if (hasFailure !== 0 && hasFailure !== 1)
      throw new Error('Invalid Orchestra initialization failure flag');
    if (bytes.length !== i + (hasFailure ? 28 : 0))
      throw new Error('Invalid Orchestra initialization failure length');
    if (hasFailure) {
      const sequence = next();
      const failedRequestId = next();
      const failedFrame = next();
      const target = count();
      if (sequence !== after + 1n || !failedRequestId || target < 1 || target > 32767)
        throw new Error('Invalid Orchestra initialization failure');
      initializationFailure = { sequence, requestId: failedRequestId, target, frame: failedFrame };
    }
  }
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
    ...(initializationFailure ? { initializationFailure } : {}),
  };
}
