import { isUtf8 } from 'node:buffer';

const VERSION = 1;
const MAX_PAYLOAD_BYTES = 16 * 1024 * 1024;
const MAX_DIAGNOSTIC_BYTES = 16 * 1024;
const MAX_ROWS = 4096;
const MAX_PFIELDS = 4096;
const MAX_U64 = (1n << 64n) - 1n;
const dispositions = [
  'rejected',
  'admitted',
  'cancelled',
  'started',
  'released',
  'finished',
  'runtime-failure',
  'submitted',
  'evaluated',
] as const;

export interface ProjectPerformanceIdentity {
  session: bigint;
  generation: bigint;
  request: bigint;
}

type ProjectInputField = number | string;

export type ProjectInputRow = {
  token: bigint;
  onsetFrames: bigint;
  /** Original audible p3, including a negative value for a held event. */
  duration: number;
  pfields: readonly ProjectInputField[];
} & ({ instrument: number; target: number } | { instrument: string; target?: number });

export interface ProjectInputBatch {
  identity: ProjectPerformanceIdentity;
  owner: bigint;
  epoch: bigint;
  revision: bigint;
  rows: readonly ProjectInputRow[];
}

export interface ProjectInputRelease {
  identity: ProjectPerformanceIdentity;
  owner: bigint;
  token?: bigint;
}

export interface ProjectEvaluate {
  identity: ProjectPerformanceIdentity;
  language: 'orchestra' | 'score';
  text: string;
}

export type ProjectPerformanceDisposition = (typeof dispositions)[number];

export interface ProjectPerformanceReceipt {
  identity: ProjectPerformanceIdentity;
  disposition: ProjectPerformanceDisposition;
  frame?: bigint;
  token?: bigint;
  diagnostic: string;
}

type ProjectPerformanceFailure = {
  ok: false;
  message: string;
  unsupported?: true;
  uncertain?: true;
};
export type ProjectPerformanceReply =
  | { ok: true; receipt: ProjectPerformanceReceipt }
  | ProjectPerformanceFailure;
export type ProjectPerformanceReadReply =
  | { ok: true; receipts: readonly ProjectPerformanceReceipt[] }
  | ProjectPerformanceFailure;

function requireU64(value: bigint, label: string, minimum = 0n): void {
  if (typeof value !== 'bigint' || value < minimum || value > MAX_U64)
    throw new Error(`Invalid project performance ${label}`);
}

class Writer {
  private bytes = Buffer.alloc(128);
  private offset = 0;

  private reserve(length: number): number {
    const start = this.offset;
    const end = start + length;
    if (end > MAX_PAYLOAD_BYTES) throw new Error('Project performance payload exceeds 16 MiB');
    if (end > this.bytes.length) {
      const grown = Buffer.alloc(Math.min(MAX_PAYLOAD_BYTES, Math.max(end, this.bytes.length * 2)));
      this.bytes.copy(grown, 0, 0, start);
      this.bytes = grown;
    }
    this.offset = end;
    return start;
  }

  u8(value: number): void {
    const offset = this.reserve(1);
    this.bytes.writeUInt8(value, offset);
  }

  u16(value: number): void {
    const offset = this.reserve(2);
    this.bytes.writeUInt16LE(value, offset);
  }

  u32(value: number): void {
    const offset = this.reserve(4);
    this.bytes.writeUInt32LE(value, offset);
  }

  u64(value: bigint, label: string, minimum = 0n): void {
    requireU64(value, label, minimum);
    const offset = this.reserve(8);
    this.bytes.writeBigUInt64LE(value, offset);
  }

  f64(value: number): void {
    if (!Number.isFinite(value)) throw new Error('Non-finite project performance number');
    const offset = this.reserve(8);
    this.bytes.writeDoubleLE(value, offset);
  }

  text(value: string): void {
    if (typeof value !== 'string' || value.includes('\0'))
      throw new Error('Invalid project performance text');
    const length = Buffer.byteLength(value);
    this.u32(length);
    const offset = this.reserve(length);
    this.bytes.write(value, offset, length, 'utf8');
    if (this.bytes.toString('utf8', offset, offset + length) !== value)
      throw new Error('Invalid project performance Unicode');
  }

  identity(identity: ProjectPerformanceIdentity): void {
    this.u8(VERSION);
    this.u64(identity.session, 'session', 1n);
    this.u64(identity.generation, 'generation', 1n);
    this.u64(identity.request, 'request', 1n);
  }

  field(value: ProjectInputField): void {
    if (typeof value === 'number') {
      this.u8(0);
      this.f64(value);
    } else {
      this.u8(1);
      this.text(value);
    }
  }

  finish(): Buffer {
    return this.bytes.subarray(0, this.offset);
  }
}

export function encodeProjectInputBatch(batch: ProjectInputBatch): Buffer {
  if (batch.rows.length === 0 || batch.rows.length > MAX_ROWS)
    throw new Error('Invalid project performance row count');
  const writer = new Writer();
  writer.identity(batch.identity);
  writer.u64(batch.owner, 'owner', 1n);
  writer.u64(batch.epoch, 'epoch');
  writer.u64(batch.revision, 'revision');
  writer.u16(batch.rows.length);
  const tokens = new Set<bigint>();
  for (const row of batch.rows) {
    if (tokens.has(row.token)) throw new Error('Duplicate project performance voice token');
    tokens.add(row.token);
    writer.u64(row.token, 'token', 1n);
    writer.u64(row.onsetFrames, 'onset');
    writer.f64(row.duration);
    if (
      (row.target !== undefined &&
        (!Number.isInteger(row.target) || row.target < 1 || row.target > 0xffffffff)) ||
      (typeof row.instrument === 'number' && (row.instrument <= 0 || row.target === undefined)) ||
      row.instrument === ''
    )
      throw new Error('Invalid project performance instrument target');
    writer.u32(row.target ?? 0);
    writer.field(row.instrument);
    if (row.pfields.length > MAX_PFIELDS) throw new Error('Too many project performance p-fields');
    writer.u16(row.pfields.length);
    for (const field of row.pfields) writer.field(field);
  }
  return writer.finish();
}

export function encodeProjectInputRelease(release: ProjectInputRelease): Buffer {
  const writer = new Writer();
  writer.identity(release.identity);
  writer.u64(release.owner, 'owner', 1n);
  writer.u64(release.token ?? 0n, 'token', release.token === undefined ? 0n : 1n);
  return writer.finish();
}

export function encodeProjectInputPanic(identity: ProjectPerformanceIdentity): Buffer {
  const writer = new Writer();
  writer.identity(identity);
  return writer.finish();
}

export function encodeProjectInputRead(identity: ProjectPerformanceIdentity): Buffer {
  const writer = new Writer();
  writer.identity(identity);
  return writer.finish();
}

export function encodeProjectEvaluate(evaluation: ProjectEvaluate): Buffer {
  const writer = new Writer();
  writer.identity(evaluation.identity);
  if (evaluation.language !== 'orchestra' && evaluation.language !== 'score')
    throw new Error('Invalid project evaluation language');
  writer.u8(evaluation.language === 'score' ? 1 : 0);
  writer.text(evaluation.text);
  return writer.finish();
}

class Reader {
  private offset = 0;

  constructor(private readonly bytes: Buffer) {
    if (bytes.length > MAX_PAYLOAD_BYTES)
      throw new Error('Project performance payload exceeds 16 MiB');
  }

  private take(length: number): number {
    const start = this.offset;
    if (length > this.bytes.length - start)
      throw new Error('Truncated project performance receipt');
    this.offset += length;
    return start;
  }

  private u8(): number {
    return this.bytes.readUInt8(this.take(1));
  }

  private u64(): bigint {
    return this.bytes.readBigUInt64LE(this.take(8));
  }

  identity(expected: ProjectPerformanceIdentity, matchRequest = true): ProjectPerformanceIdentity {
    if (this.u8() !== VERSION) throw new Error('Unknown project performance receipt version');
    const session = this.u64();
    const generation = this.u64();
    const request = this.u64();
    if (
      !session ||
      !generation ||
      !request ||
      session !== expected.session ||
      generation !== expected.generation ||
      (matchRequest && request !== expected.request)
    )
      throw new Error('Unexpected project performance receipt identity');
    return { session, generation, request };
  }

  count(): number {
    const value = this.bytes.readUInt16LE(this.take(2));
    if (value > MAX_ROWS) throw new Error('Invalid project performance receipt count');
    return value;
  }

  receipt(expected: ProjectPerformanceIdentity, matchRequest: boolean): ProjectPerformanceReceipt {
    const identity = this.identity(expected, matchRequest);
    const disposition = dispositions[this.u8()];
    const flags = this.u8();
    if (!disposition || flags > 3) throw new Error('Invalid project performance receipt');
    const frame = flags & 1 ? this.u64() : undefined;
    const token = flags & 2 ? this.u64() : undefined;
    if (token === 0n) throw new Error('Invalid project performance receipt token');
    const length = this.bytes.readUInt32LE(this.take(4));
    if (length > MAX_DIAGNOSTIC_BYTES)
      throw new Error('Invalid project performance diagnostic length');
    const offset = this.take(length);
    const detail = this.bytes.subarray(offset, offset + length);
    if (detail.includes(0) || !isUtf8(detail))
      throw new Error('Invalid project performance diagnostic text');
    return {
      identity,
      disposition,
      ...(frame !== undefined ? { frame } : {}),
      ...(token !== undefined ? { token } : {}),
      diagnostic: detail.toString(),
    };
  }

  finish(): void {
    if (this.offset !== this.bytes.length)
      throw new Error('Trailing project performance receipt bytes');
  }
}

export function decodeProjectPerformanceReceipt(
  bytes: Buffer,
  expected: ProjectPerformanceIdentity,
): ProjectPerformanceReceipt {
  const reader = new Reader(bytes);
  const receipt = reader.receipt(expected, true);
  reader.finish();
  return receipt;
}

export function decodeProjectPerformanceReceipts(
  bytes: Buffer,
  expected: ProjectPerformanceIdentity,
): ProjectPerformanceReceipt[] {
  const reader = new Reader(bytes);
  reader.identity(expected);
  const count = reader.count();
  const receipts: ProjectPerformanceReceipt[] = [];
  for (let i = 0; i < count; i++) receipts.push(reader.receipt(expected, false));
  reader.finish();
  return receipts;
}
