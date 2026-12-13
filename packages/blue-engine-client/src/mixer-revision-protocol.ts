import { isUtf8 } from 'node:buffer';

export const CMD_MIXER_REVISION_STATUS = 0x40;
export const CMD_MIXER_REVISION_PREPARE = 0x41;
export const CMD_MIXER_REVISION_PUBLISH = 0x42;
export const CMD_MIXER_REVISION_CANCEL = 0x43;
export const CMD_MIXER_REVISION_INSPECT = 0x44;
export const CMD_MIXER_STRING_WRITE = 0x45;
export const CMD_MIXER_NUMBER_WRITE = 0x46;

const MAX_ID_BYTES = 128;
const MAX_DETAIL_BYTES = 1024;
const MAX_SITES = 512;
const MAX_ENTRIES = 2048;
const MAX_EFFECTS = 1024;
const MAX_COLD_EFFECTS = 16;
const MAX_SOURCE_BYTES = 65_536;
const MAX_CONTROL_CHANNEL_BYTES = 63;
const MAX_CONTROL_STRING_BYTES = 4096;
const MAX_NUMERIC_CONTROLS = 128;
const MAX_STRING_CONTROLS = 64;
const MAX_RECEIPTS = 128;
const MAX_COMPILER_PROGRAMS = 1024;
const MAX_COMPILED_SOURCE_BYTES = 16 * 1024 * 1024;
const FENCE_BYTES = 32;
const MAX_U64 = (1n << 64n) - 1n;

/** In live-mixer-v2 the high bit retains a bypassed effect at its chain position. */
export const MIXER_BYPASS_TOKEN_FLAG = 0x8000;

function mixerOwnerId(token: number): number {
  if (!Number.isInteger(token) || token < 0) throw new RangeError('Invalid mixer revision entry');
  if (token < MAX_ENTRIES) return token;
  const slot = token - MIXER_BYPASS_TOKEN_FLAG;
  if (slot >= 0 && slot < MAX_EFFECTS) return slot;
  throw new RangeError('Invalid mixer revision entry');
}

export interface MixerRevisionFence {
  readonly documentId: string;
  readonly engineGeneration: bigint;
  readonly requestId: bigint;
  readonly baseRevision: bigint;
  readonly desiredRevision: bigint;
}

export interface MixerRevisionColdOwner {
  readonly slot: number;
  readonly stereo: boolean;
  readonly opcode: string;
  readonly source: string;
  readonly numeric?: readonly { readonly channel: string; readonly value: number }[];
  readonly strings?: readonly { readonly channel: string; readonly value: string }[];
}

export interface MixerRevisionCandidate {
  readonly fence: MixerRevisionFence;
  /** One ordered row per startup site. Each owner or fixed send token occurs at most once. */
  readonly chains: readonly (readonly number[])[];
  readonly coldOwners?: readonly MixerRevisionColdOwner[];
}

export interface MixerRevisionStatus {
  readonly configured: boolean;
  readonly ready: boolean;
  readonly tail: boolean;
  readonly cold: boolean;
  readonly coldControls?: boolean;
  readonly stringControls?: boolean;
  readonly engineGeneration: bigint;
  readonly audibleRevision: bigint;
  readonly maxSites: number;
  readonly maxEntries: number;
  readonly maxReceipts: number;
  readonly frame?: bigint;
  readonly sampleRate?: number;
  readonly coldOwned?: number;
  readonly coldReserved?: number;
  readonly draining?: number;
  readonly snapshot?: MixerRevisionSnapshot;
}

export interface MixerRevisionSnapshot {
  readonly activeOwners: number;
  readonly highWater: number;
  readonly residentOwners: number;
  readonly released: bigint;
  readonly documentId: string | null;
  readonly lastApplied?: {
    readonly requestId: bigint;
    readonly desiredRevision: bigint;
    readonly sampleFrame: bigint;
    readonly order: number;
  };
  readonly chains: readonly (readonly number[])[];
  readonly compilerProgramsUsed?: number;
  readonly maxCompilerPrograms?: number;
  readonly compiledSourceBytes?: number;
  readonly maxCompiledSourceBytes?: number;
}

export interface MixerControlTarget {
  readonly fence: MixerRevisionFence;
  readonly token: number;
  readonly channel: string;
}

export interface MixerStringWrite extends MixerControlTarget {
  readonly value: string;
}

export interface MixerNumberWrite extends MixerControlTarget {
  readonly value: number;
}

const outcomes = [
  'unknown',
  'prepared',
  'pending',
  'applied',
  'cancelled',
  'stale-base',
  'unsupported',
  'failed',
  'capacity',
  'session-ended',
] as const;

export type MixerRevisionOutcome = (typeof outcomes)[number];
export type MixerRevisionReceipt =
  | { outcome: 'applied'; audibleRevision: bigint; sampleFrame: bigint; order: number }
  | {
      outcome: 'prepared' | 'pending';
      audibleRevision: bigint;
      readyFrame?: bigint;
      detail?: string;
    }
  | {
      outcome: Exclude<MixerRevisionOutcome, 'applied' | 'prepared' | 'pending'>;
      audibleRevision: bigint;
      detail?: string;
      failedColdSlot?: number;
      capacityReason?: 'processor-slots' | 'compiler-budget';
    };

export type MixerRevisionReply =
  | { ok: true; receipt: MixerRevisionReceipt }
  | { ok: false; message: string; uncertain?: true };

function encodeColdControlRecords(owner: MixerRevisionColdOwner): Buffer {
  const numeric = owner.numeric ?? [];
  const strings = owner.strings ?? [];
  if (numeric.length > MAX_NUMERIC_CONTROLS || strings.length > MAX_STRING_CONTROLS) {
    throw new RangeError('Too many cold mixer controls');
  }
  const aliases = new Set<string>();
  const channelHeader = (channel: string, suffixBytes: number) => {
    if (
      !/^[A-Za-z][A-Za-z0-9_]*$/.test(channel) ||
      channel.length > MAX_CONTROL_CHANNEL_BYTES ||
      aliases.has(channel)
    ) {
      throw new RangeError('Invalid cold mixer control channel');
    }
    aliases.add(channel);
    const bytes = Buffer.alloc(2 + channel.length + suffixBytes);
    bytes.writeUInt16LE(channel.length);
    bytes.write(channel, 2, 'ascii');
    return bytes;
  };

  const numericCount = Buffer.alloc(2);
  numericCount.writeUInt16LE(numeric.length);
  const stringCount = Buffer.alloc(2);
  stringCount.writeUInt16LE(strings.length);
  const numericRecords = numeric.map(({ channel, value }) => {
    if (!Number.isFinite(value)) throw new RangeError('Invalid cold mixer control value');
    const bytes = channelHeader(channel, 8);
    bytes.writeDoubleLE(value, 2 + channel.length);
    return bytes;
  });
  const stringRecords = strings.map(({ channel, value }) => {
    const text = Buffer.from(value, 'utf8');
    if (
      text.length > MAX_CONTROL_STRING_BYTES ||
      value.includes('\0') ||
      text.toString('utf8') !== value
    ) {
      throw new RangeError('Invalid cold mixer string value');
    }
    const bytes = channelHeader(channel, 2 + text.length);
    const offset = bytes.writeUInt16LE(text.length, 2 + channel.length);
    text.copy(bytes, offset);
    return bytes;
  });
  return Buffer.concat([numericCount, ...numericRecords, stringCount, ...stringRecords]);
}

export function encodeMixerRevisionCommand(
  fence: MixerRevisionFence,
  chains?: MixerRevisionCandidate['chains'],
  coldOwners: readonly MixerRevisionColdOwner[] = [],
  reportColdFailure = false,
  reportCapacityReason = false,
): Buffer {
  const { documentId, engineGeneration, requestId, baseRevision, desiredRevision } = fence;
  if (!/^[A-Za-z0-9_.:-]+$/.test(documentId) || documentId.length > MAX_ID_BYTES) {
    throw new RangeError('Invalid mixer revision document ID');
  }
  if (
    engineGeneration === 0n ||
    requestId === 0n ||
    [engineGeneration, requestId, baseRevision, desiredRevision].some(
      (value) => typeof value !== 'bigint' || value < 0n || value > MAX_U64,
    )
  ) {
    throw new RangeError('Invalid mixer revision fence');
  }

  const seen = new Set<number>();
  let chainBytes = 0;
  if (chains) {
    if (chains.length > MAX_SITES) throw new RangeError('Too many mixer revision sites');
    for (const chain of chains) {
      for (const token of chain) {
        const id = mixerOwnerId(token);
        if (seen.has(id)) {
          throw new RangeError('Invalid or repeated mixer revision entry');
        }
        seen.add(id);
      }
    }
    chainBytes = 2 * (1 + chains.length + seen.size);
  }

  if (coldOwners.length > MAX_COLD_EFFECTS) throw new RangeError('Too many cold mixer owners');
  const coldSlots = new Set<number>();
  const descriptors = coldOwners.map((owner) => {
    const { slot, stereo, opcode, source } = owner;
    const sourceBytes = Buffer.byteLength(source, 'utf8');
    if (
      slot >= MAX_EFFECTS ||
      !seen.has(slot) ||
      coldSlots.has(slot) ||
      !/^[A-Za-z][A-Za-z0-9_]{0,127}$/.test(opcode) ||
      sourceBytes === 0 ||
      sourceBytes > MAX_SOURCE_BYTES ||
      source.includes('\0') ||
      Buffer.from(source, 'utf8').toString('utf8') !== source
    ) {
      throw new RangeError('Invalid cold mixer owner');
    }
    coldSlots.add(slot);
    return { slot, stereo, opcode, source, sourceBytes, controls: encodeColdControlRecords(owner) };
  });
  const coldBytes =
    descriptors.length > 0
      ? 1 +
        Number(reportColdFailure) +
        descriptors.reduce(
          (size, { opcode, sourceBytes, controls }) =>
            size + 9 + opcode.length + sourceBytes + controls.length,
          0,
        )
      : 0;

  const bytes = Buffer.alloc(2 + documentId.length + FENCE_BYTES + chainBytes + coldBytes);
  bytes.writeUInt16LE(documentId.length);
  bytes.write(documentId, 2, 'ascii');
  let offset = 2 + documentId.length;
  for (const value of [engineGeneration, requestId, baseRevision, desiredRevision]) {
    offset = bytes.writeBigUInt64LE(value, offset);
  }
  if (chains) {
    offset = bytes.writeUInt16LE(chains.length, offset);
    for (const chain of chains) {
      offset = bytes.writeUInt16LE(chain.length, offset);
      for (const token of chain) offset = bytes.writeUInt16LE(token, offset);
    }
  }
  if (descriptors.length > 0) {
    offset = bytes.writeUInt8(descriptors.length, offset);
    for (const { slot, stereo, opcode, source, sourceBytes, controls } of descriptors) {
      offset = bytes.writeUInt16LE(slot, offset);
      offset = bytes.writeUInt8(stereo ? 1 : 0, offset);
      offset = bytes.writeUInt16LE(opcode.length, offset);
      offset += bytes.write(opcode, offset, 'ascii');
      offset = bytes.writeUInt32LE(sourceBytes, offset);
      offset += bytes.write(source, offset, 'utf8');
      offset += controls.copy(bytes, offset);
    }
    if (reportColdFailure) bytes.writeUInt8(reportCapacityReason ? 3 : 1, offset);
  }
  return bytes;
}

function encodeMixerControlTarget(
  { fence, token, channel }: MixerControlTarget,
  valueBytes: number,
): Buffer {
  if (
    !Number.isInteger(token) ||
    token < 0 ||
    token >= MAX_EFFECTS ||
    !/^[A-Za-z][A-Za-z0-9_]*$/.test(channel) ||
    channel.length > MAX_CONTROL_CHANNEL_BYTES
  )
    throw new RangeError('Invalid live mixer control owner or channel');
  const header = encodeMixerRevisionCommand(fence);
  const payload = Buffer.alloc(header.length + 4 + channel.length + valueBytes);
  let offset = header.copy(payload);
  offset = payload.writeUInt16LE(token, offset);
  offset = payload.writeUInt16LE(channel.length, offset);
  payload.write(channel, offset, 'ascii');
  return payload;
}

export function encodeMixerStringWrite(update: MixerStringWrite): Buffer {
  const { value } = update;
  const encodedValue = Buffer.from(value, 'utf8');
  if (
    encodedValue.length > MAX_CONTROL_STRING_BYTES ||
    value.includes('\0') ||
    encodedValue.toString('utf8') !== value
  ) {
    throw new RangeError('Invalid live mixer string value');
  }
  const payload = encodeMixerControlTarget(update, 2 + encodedValue.length);
  const offset = payload.writeUInt16LE(
    encodedValue.length,
    payload.length - 2 - encodedValue.length,
  );
  encodedValue.copy(payload, offset);
  return payload;
}

export function encodeMixerNumberWrite(update: MixerNumberWrite): Buffer {
  if (!Number.isFinite(update.value)) throw new RangeError('Invalid live mixer numeric value');
  const payload = encodeMixerControlTarget(update, 8);
  payload.writeDoubleLE(update.value, payload.length - 8);
  return payload;
}

function decodeMixerSnapshot(
  bytes: Buffer,
  maxSites: number,
  maxEntries: number,
  audibleRevision: bigint,
  frame: bigint,
  maxResident: number,
): MixerRevisionSnapshot {
  // The dynamic portion starts with the document length and ends with the site rows.
  if (bytes.length < 46) throw new RangeError('Incomplete live mixer snapshot');
  const activeOwners = bytes.readUInt16LE(0);
  const highWater = bytes.readUInt16LE(2);
  const residentOwners = bytes.readUInt16LE(4);
  const released = bytes.readBigUInt64LE(6);
  const documentSize = bytes.readUInt16LE(14);
  let offset = 16 + documentSize;
  if (
    documentSize > MAX_ID_BYTES ||
    offset + 30 > bytes.length ||
    activeOwners > highWater ||
    activeOwners > residentOwners ||
    highWater > MAX_EFFECTS ||
    residentOwners > maxResident
  )
    throw new RangeError('Invalid live mixer snapshot');
  const idBytes = bytes.subarray(16, offset);
  const documentId = documentSize ? idBytes.toString('latin1') : null;
  if (documentId !== null && !/^[A-Za-z0-9_.:-]+$/.test(documentId)) {
    throw new RangeError('Invalid live mixer snapshot document');
  }
  const requestId = bytes.readBigUInt64LE(offset);
  const desiredRevision = bytes.readBigUInt64LE(offset + 8);
  const sampleFrame = bytes.readBigUInt64LE(offset + 16);
  const order = bytes.readUInt32LE(offset + 24);
  const siteCount = bytes.readUInt16LE(offset + 28);
  offset += 30;
  if (
    siteCount > maxSites ||
    sampleFrame > frame ||
    (audibleRevision > 0n && (!documentId || !requestId)) ||
    (audibleRevision === 0n &&
      (requestId !== 0n || desiredRevision !== 0n || sampleFrame !== 0n || order !== 0))
  )
    throw new RangeError('Invalid live mixer snapshot receipt');

  const tokens = new Set<number>();
  let sounding = 0;
  const chains: number[][] = [];
  for (let site = 0; site < siteCount; site += 1) {
    if (offset + 2 > bytes.length) throw new RangeError('Incomplete live mixer snapshot site');
    const count = bytes.readUInt16LE(offset);
    offset += 2;
    if (offset + count * 2 > bytes.length || tokens.size + count > maxEntries) {
      throw new RangeError('Invalid live mixer snapshot site');
    }
    const chain = [];
    for (let i = 0; i < count; i += 1) {
      const token = bytes.readUInt16LE(offset);
      const id = mixerOwnerId(token);
      if (tokens.has(id)) throw new RangeError('Invalid live mixer snapshot owner');
      tokens.add(id);
      if (token < MAX_EFFECTS) sounding++;
      chain.push(token);
      offset += 2;
    }
    chains.push(chain);
  }
  if (sounding !== activeOwners) {
    throw new RangeError('Invalid live mixer snapshot owner count');
  }
  const compilerBudget =
    bytes.length === offset ? undefined : decodeCompilerBudget(bytes.subarray(offset));
  return {
    ...compilerBudget,
    activeOwners,
    highWater,
    residentOwners,
    released,
    documentId,
    chains,
    ...(requestId ? { lastApplied: { requestId, desiredRevision, sampleFrame, order } } : {}),
  };
}

function decodeCompilerBudget(bytes: Buffer) {
  if (bytes.length !== 16) throw new RangeError('Invalid live mixer compiler budget length');
  const compilerProgramsUsed = bytes.readUInt32LE(0);
  const maxCompilerPrograms = bytes.readUInt32LE(4);
  const compiledSourceBytes = bytes.readUInt32LE(8);
  const maxCompiledSourceBytes = bytes.readUInt32LE(12);
  if (
    maxCompilerPrograms === 0 ||
    maxCompilerPrograms > MAX_COMPILER_PROGRAMS ||
    compilerProgramsUsed > maxCompilerPrograms ||
    maxCompiledSourceBytes === 0 ||
    maxCompiledSourceBytes > MAX_COMPILED_SOURCE_BYTES ||
    compiledSourceBytes > maxCompiledSourceBytes
  ) {
    throw new RangeError('Invalid live mixer compiler budget');
  }
  return { compilerProgramsUsed, maxCompilerPrograms, compiledSourceBytes, maxCompiledSourceBytes };
}

export function decodeMixerRevisionStatus(bytes: Buffer): MixerRevisionStatus {
  const flags = bytes[0] ?? 0;
  const cold = (flags & 8) !== 0;
  const resources = cold || (flags & 32) !== 0;
  const hasSnapshot = (flags & 64) !== 0;
  const prefixSize = resources ? 41 : 23;
  if (
    bytes.length < prefixSize ||
    (!hasSnapshot && bytes.length !== prefixSize) ||
    (hasSnapshot && !resources)
  ) {
    throw new RangeError('Invalid mixer revision status size');
  }
  const configured = (flags & 1) !== 0;
  const ready = (flags & 2) !== 0;
  const engineGeneration = bytes.readBigUInt64LE(1);
  const audibleRevision = bytes.readBigUInt64LE(9);
  const maxSites = bytes.readUInt16LE(17);
  const maxEntries = bytes.readUInt16LE(19);
  const maxReceipts = bytes.readUInt16LE(21);
  const frame = resources ? bytes.readBigUInt64LE(23) : 0n;
  if (
    maxSites > MAX_SITES ||
    maxEntries > MAX_ENTRIES ||
    maxReceipts > MAX_RECEIPTS ||
    (resources &&
      (bytes.readUInt32LE(31) === 0 ||
        bytes.readUInt16LE(35) + bytes.readUInt16LE(37) > MAX_COLD_EFFECTS ||
        bytes.readUInt16LE(39) > MAX_EFFECTS)) ||
    (ready && (!configured || !engineGeneration || !maxSites || !maxEntries || !maxReceipts))
  ) {
    throw new RangeError('Invalid mixer revision status');
  }
  return {
    configured,
    ready,
    tail: ready && (flags & 4) !== 0,
    cold: ready && cold,
    ...(cold ? { coldControls: ready && (flags & 16) !== 0 } : {}),
    ...(ready && (flags & 128) !== 0 ? { stringControls: true } : {}),
    ...(resources
      ? {
          frame,
          sampleRate: bytes.readUInt32LE(31),
          ...(cold
            ? { coldOwned: bytes.readUInt16LE(35), coldReserved: bytes.readUInt16LE(37) }
            : {}),
          draining: bytes.readUInt16LE(39),
        }
      : {}),
    ...(hasSnapshot
      ? {
          snapshot: decodeMixerSnapshot(
            bytes.subarray(prefixSize),
            maxSites,
            maxEntries,
            audibleRevision,
            frame,
            MAX_EFFECTS + (cold ? MAX_COLD_EFFECTS : 0),
          ),
        }
      : {}),
    engineGeneration,
    audibleRevision,
    maxSites,
    maxEntries,
    maxReceipts,
  };
}

export function decodeMixerRevisionReceipt(
  bytes: Buffer,
  fence: MixerRevisionFence,
): MixerRevisionReceipt {
  const headerSize = 47;
  if (bytes.length < headerSize) throw new RangeError('Incomplete mixer revision receipt');
  const outcome = outcomes[bytes.readUInt8(0)];
  const generation = bytes.readBigUInt64LE(1);
  const audibleRevision = bytes.readBigUInt64LE(9);
  const requestId = bytes.readBigUInt64LE(17);
  const desiredRevision = bytes.readBigUInt64LE(25);
  const sampleFrame = bytes.readBigUInt64LE(33);
  const order = bytes.readUInt32LE(41);
  const detailSize = bytes.readUInt16LE(45);
  const detail = bytes.subarray(headerSize);
  if (
    !outcome ||
    (outcome !== 'session-ended' && generation !== fence.engineGeneration) ||
    requestId !== fence.requestId ||
    desiredRevision !== fence.desiredRevision ||
    detailSize !== detail.length ||
    detailSize > MAX_DETAIL_BYTES ||
    !isUtf8(detail)
  ) {
    throw new RangeError('Invalid or mismatched mixer revision receipt');
  }
  if (outcome === 'applied') {
    // The engine can answer an old request after later revisions. The receipt always carries
    // the original applied revision, in addition to its original frame and order.
    if (audibleRevision !== fence.baseRevision + 1n) {
      throw new RangeError('Invalid applied mixer revision');
    }
    return { outcome, audibleRevision, sampleFrame, order };
  }
  const description = detailSize > 0 ? { detail: detail.toString('utf8') } : {};
  if (outcome === 'prepared' || outcome === 'pending') {
    if (order !== 0) throw new RangeError('Unexpected pending mixer revision order');
    return { outcome, audibleRevision, readyFrame: sampleFrame, ...description };
  }
  const slot = order & 0xffff;
  const reason = order >>> 16;
  const failedColdSlot = slot === 0 ? undefined : slot - 1;
  const capacityReason =
    reason === 1 ? 'processor-slots' : reason === 2 ? 'compiler-budget' : undefined;
  if (
    sampleFrame !== 0n ||
    (reason > 0 && (!capacityReason || outcome !== 'capacity')) ||
    (failedColdSlot !== undefined &&
      ((outcome !== 'unsupported' &&
        outcome !== 'failed' &&
        capacityReason !== 'compiler-budget') ||
        failedColdSlot >= MAX_EFFECTS))
  ) {
    throw new RangeError('Unexpected mixer revision frame or failed processor slot');
  }
  return {
    outcome,
    audibleRevision,
    ...description,
    ...(failedColdSlot === undefined ? {} : { failedColdSlot }),
    ...(capacityReason === undefined ? {} : { capacityReason }),
  };
}
