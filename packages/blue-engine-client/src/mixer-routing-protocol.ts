import {
  MIXER_BYPASS_TOKEN_FLAG,
  decodeMixerRevisionStatus,
  encodeMixerRevisionCommand,
  type MixerRevisionCandidate,
  type MixerRevisionFence,
  type MixerRevisionStatus,
} from './mixer-revision-protocol';

export const CMD_ROUTE_STATUS = 0x47;
export const CMD_ROUTE_PREPARE = 0x48;
export const CMD_ROUTE_PUBLISH = 0x49;
export const CMD_ROUTE_CANCEL = 0x4a;
export const CMD_ROUTE_INSPECT = 0x4b;
export const CMD_ROUTE_CONTROL = 0x4c;

export interface MixerRouteStrip {
  readonly slot: number;
  /** Source, return or Master. Master alone has output 65535. */
  readonly role: 0 | 1 | 2;
  readonly output: number;
  readonly incarnation: bigint;
  readonly levelDb: number;
  readonly pan: number;
  readonly gate: number;
}
export interface MixerRouteSend {
  readonly token: number;
  readonly incarnation: bigint;
  readonly destination: number;
  readonly enabled: boolean;
  readonly amount: number;
  readonly gate: number;
}
export interface MixerRoutingGraph {
  readonly ingressEpoch: bigint;
  readonly strips: readonly MixerRouteStrip[];
  readonly sends: readonly MixerRouteSend[];
}
export interface MixerRoutingCandidate extends MixerRoutingGraph, MixerRevisionCandidate {}
export interface MixerRoutingStatus extends MixerRoutingGraph, MixerRevisionStatus {
  readonly maxStrips: number;
  readonly maxSends: number;
}
export interface MixerRoutingControl {
  readonly fence: MixerRevisionFence;
  readonly slot: number;
  readonly incarnation: bigint;
  readonly sequence: bigint;
  /** Send level, fader dB, pan, strip gate, Send gate. */
  readonly kind: 0 | 1 | 2 | 3 | 4;
  readonly value: number;
}

function check(condition: unknown): asserts condition {
  if (!condition) throw new RangeError('Invalid live mixer routing payload');
}
const identity = (n: bigint) => typeof n === 'bigint' && n > 0n && n < 1n << 64n;
const unit = (n: number) => Number.isFinite(n) && n >= 0 && n <= 1;
const gain = (db: number) =>
  (Number.isFinite(db) || db === -Infinity) && Number.isFinite(10 ** (db / 20));
const index = (n: number, max: number) => Number.isInteger(n) && n >= 0 && n < max;
const stripBytes = 37,
  sendBytes = 29;
function validate(
  graph: MixerRoutingGraph,
  chains?: MixerRevisionCandidate['chains'],
  maxStrips = 256,
  maxSends = 1024,
) {
  const { ingressEpoch, strips, sends } = graph;
  check(identity(ingressEpoch) && strips.length <= maxStrips && sends.length <= maxSends);
  const bySlot = new Map(strips.map((s) => [s.slot, s]));
  check(bySlot.size === strips.length && strips.filter((s) => s.role === 2).length === 1);
  const destination = (slot: number) => bySlot.has(slot) && bySlot.get(slot)!.role !== 0;
  for (const s of strips) {
    check(
      index(s.slot, maxStrips) &&
        index(s.role, 3) &&
        identity(s.incarnation) &&
        gain(s.levelDb) &&
        Number.isFinite(s.pan) &&
        Math.abs(s.pan) <= 1 &&
        unit(s.gate),
    );
    check(s.role === 2 ? s.output === 65535 : s.slot !== s.output && destination(s.output));
  }
  const remaining = new Map(sends.map((s) => [s.token, s]));
  check(remaining.size === sends.length);
  for (const s of sends) {
    check(
      index(s.token - 1024, 1024) &&
        identity(s.incarnation) &&
        destination(s.destination) &&
        typeof s.enabled === 'boolean' &&
        unit(s.amount) &&
        unit(s.gate),
    );
  }
  if (chains) {
    check(chains.length === 512);
    for (const [site, tokens] of chains.entries()) {
      const strip = bySlot.get(site >> 1);
      check(!tokens.length || strip);
      for (const token of tokens) {
        if (token < 1024 || token >= MIXER_BYPASS_TOKEN_FLAG) continue;
        const send = remaining.get(token);
        check(send && strip && strip.role !== 2 && strip.slot !== send.destination);
        remaining.delete(token);
      }
    }
    check(!remaining.size);
  }
}

export function encodeMixerRoutingPrepare(input: MixerRoutingCandidate): Buffer {
  validate(input, input.chains);
  const revision = encodeMixerRevisionCommand(
    input.fence,
    input.chains,
    input.coldOwners,
    true,
    true,
  );
  const out = Buffer.alloc(
    13 + revision.length + 4 + input.strips.length * stripBytes + input.sends.length * sendBytes,
  );
  out[0] = 1;
  out.writeBigUInt64LE(input.ingressEpoch, 1);
  out.writeUInt32LE(revision.length, 9);
  let offset = 13 + revision.copy(out, 13);
  offset = out.writeUInt16LE(input.strips.length, offset);
  for (const s of input.strips) {
    offset = out.writeUInt16LE(s.slot, offset);
    offset = out.writeUInt8(s.role, offset);
    offset = out.writeUInt16LE(s.output, offset);
    offset = out.writeBigUInt64LE(s.incarnation, offset);
    offset = out.writeDoubleLE(s.levelDb, offset);
    offset = out.writeDoubleLE(s.pan, offset);
    offset = out.writeDoubleLE(s.gate, offset);
  }
  offset = out.writeUInt16LE(input.sends.length, offset);
  for (const s of input.sends) {
    offset = out.writeUInt16LE(s.token, offset);
    offset = out.writeBigUInt64LE(s.incarnation, offset);
    offset = out.writeUInt16LE(s.destination, offset);
    offset = out.writeUInt8(Number(s.enabled), offset);
    offset = out.writeDoubleLE(s.amount, offset);
    offset = out.writeDoubleLE(s.gate, offset);
  }
  return out;
}

export function encodeMixerRoutingControl(input: MixerRoutingControl): Buffer {
  const { fence, slot, incarnation, sequence, kind, value } = input;
  check(identity(incarnation) && identity(sequence) && index(kind, 5));
  check(kind === 0 || kind === 4 ? index(slot - 1024, 1024) : index(slot, 256));
  check(
    kind === 1
      ? gain(value)
      : kind === 2
        ? Number.isFinite(value) && Math.abs(value) <= 1
        : unit(value),
  );
  const body = Buffer.alloc(27);
  body.writeUInt16LE(slot);
  body.writeBigUInt64LE(incarnation, 2);
  body.writeBigUInt64LE(sequence, 10);
  body.writeUInt8(kind, 18);
  body.writeDoubleLE(value, 19);
  return Buffer.concat([encodeMixerRevisionCommand(fence), body]);
}

export function decodeMixerRoutingStatus(bytes: Buffer): MixerRoutingStatus {
  check(bytes[0] === 1);
  const ingressEpoch = bytes.readBigUInt64LE(1);
  const maxStrips = bytes.readUInt16LE(9);
  const maxSends = bytes.readUInt16LE(11);
  let offset = 17 + bytes.readUInt32LE(13);
  check(maxStrips > 0 && maxStrips <= 256 && maxSends <= 1024 && offset + 4 <= bytes.length);
  const status = decodeMixerRevisionStatus(bytes.subarray(17, offset));
  const stripCount = bytes.readUInt16LE(offset);
  offset += 2;
  check(stripCount <= maxStrips && offset + stripCount * stripBytes + 2 <= bytes.length);
  const strips: MixerRouteStrip[] = [];
  for (let i = 0; i < stripCount; i++, offset += stripBytes) {
    strips.push({
      slot: bytes.readUInt16LE(offset),
      role: bytes.readUInt8(offset + 2) as MixerRouteStrip['role'],
      output: bytes.readUInt16LE(offset + 3),
      incarnation: bytes.readBigUInt64LE(offset + 5),
      levelDb: bytes.readDoubleLE(offset + 13),
      pan: bytes.readDoubleLE(offset + 21),
      gate: bytes.readDoubleLE(offset + 29),
    });
  }
  const sendCount = bytes.readUInt16LE(offset);
  offset += 2;
  check(sendCount <= maxSends && offset + sendCount * sendBytes === bytes.length);
  const sends: MixerRouteSend[] = [];
  for (let i = 0; i < sendCount; i++, offset += sendBytes) {
    const enabled = bytes.readUInt8(offset + 12);
    check(enabled <= 1);
    sends.push({
      token: bytes.readUInt16LE(offset),
      incarnation: bytes.readBigUInt64LE(offset + 2),
      destination: bytes.readUInt16LE(offset + 10),
      enabled: Boolean(enabled),
      amount: bytes.readDoubleLE(offset + 13),
      gate: bytes.readDoubleLE(offset + 21),
    });
  }
  const graph = { ingressEpoch, strips, sends };
  validate(graph, status.snapshot?.chains, maxStrips, maxSends);
  return { ...status, ...graph, maxStrips, maxSends };
}
