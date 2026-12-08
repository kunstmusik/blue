import { describe, expect, it } from 'vite-plus/test';
import {
  decodeMixerRevisionReceipt,
  decodeMixerRevisionStatus,
  encodeMixerRevisionCommand,
  type MixerRevisionFence,
} from '../src/mixer-revision-protocol';

const fence: MixerRevisionFence = {
  documentId: 'project:42',
  engineGeneration: 2n,
  requestId: 7n,
  baseRevision: 4n,
  desiredRevision: 8n,
};

describe('live mixer revision wire', () => {
  it('encodes common fences and little-endian chains for native admission', () => {
    const bytes = encodeMixerRevisionCommand(fence, [[2, 0], [], [1]]);
    expect(bytes.toString('hex')).toBe(
      '0a0070726f6a6563743a3432' +
        '0200000000000000070000000000000004000000000000000800000000000000' +
        '0300020002000000000001000100',
    );
    expect(encodeMixerRevisionCommand(fence)).toEqual(bytes.subarray(0, 44));
  });

  it('rejects invalid identities, duplicate slots and out-of-range unsigned integers', () => {
    for (const mutation of [
      { documentId: '' },
      { documentId: 'a\0b' },
      { documentId: '💙' },
      { requestId: 0n },
      { engineGeneration: 0n },
      { baseRevision: 1n << 64n },
      { desiredRevision: -1n },
    ]) {
      expect(() => encodeMixerRevisionCommand({ ...fence, ...mutation })).toThrow(RangeError);
    }
    expect(() => encodeMixerRevisionCommand(fence, [[0], [0]])).toThrow(RangeError);
    expect(() => encodeMixerRevisionCommand(fence, [[2048]])).toThrow(RangeError);
    expect(() => encodeMixerRevisionCommand(fence, [[1.5]])).toThrow(RangeError);
    expect(() =>
      encodeMixerRevisionCommand(
        fence,
        Array.from({ length: 513 }, () => []),
      ),
    ).toThrow(RangeError);
  });

  it('validates a receipt at the acknowledged sample even above Number.MAX_SAFE_INTEGER', () => {
    const receipt = Buffer.alloc(47);
    receipt.writeUInt8(3, 0);
    receipt.writeBigUInt64LE(2n, 1);
    receipt.writeBigUInt64LE(5n, 9);
    receipt.writeBigUInt64LE(7n, 17);
    receipt.writeBigUInt64LE(8n, 25);
    receipt.writeBigUInt64LE(1n << 63n, 33);
    receipt.writeUInt32LE(6, 41);
    expect(decodeMixerRevisionReceipt(receipt, fence)).toEqual({
      outcome: 'applied',
      audibleRevision: 5n,
      sampleFrame: 1n << 63n,
      order: 6,
    });
    expect(() => decodeMixerRevisionReceipt(receipt.subarray(0, -1), fence)).toThrow(RangeError);
    expect(() => decodeMixerRevisionReceipt(receipt, { ...fence, requestId: 11n })).toThrow(
      RangeError,
    );
    expect(() => decodeMixerRevisionReceipt(receipt, { ...fence, engineGeneration: 3n })).toThrow(
      RangeError,
    );
  });

  it('requires usable, bounded resources in the session readiness response', () => {
    const status = Buffer.alloc(23);
    status.writeUInt8(7, 0);
    status.writeBigUInt64LE(42n, 1);
    status.writeUInt16LE(512, 17);
    status.writeUInt16LE(2048, 19);
    status.writeUInt16LE(128, 21);
    expect(decodeMixerRevisionStatus(status)).toEqual({
      configured: true,
      ready: true,
      tail: true,
      cold: false,
      engineGeneration: 42n,
      audibleRevision: 0n,
      maxSites: 512,
      maxEntries: 2048,
      maxReceipts: 128,
    });
    status.writeUInt16LE(0, 21);
    expect(() => decodeMixerRevisionStatus(status)).toThrow(RangeError);
  });
});

describe('cold mixer owner extension', () => {
  it('encodes bounded isolated code with numeric and UTF-8 string initial values', () => {
    const cold = {
      stereo: true,
      slot: 2,
      opcode: 'blueOwner',
      source: 'opcode blueOwner, aa, aa\nendop',
      numeric: [{ channel: 'gkGain', value: 0.75 }],
      strings: [{ channel: 'gSText', value: 'Écho' }],
    };
    const warm = encodeMixerRevisionCommand(fence, [[2]]);
    const encoded = encodeMixerRevisionCommand(fence, [[2]], [cold]);
    let offset = warm.length;
    expect(encoded.subarray(0, offset)).toEqual(warm);
    expect(encoded.readUInt8(offset++)).toBe(1);
    expect(encoded.readUInt16LE(offset)).toBe(2);
    offset += 2;
    expect(encoded.readUInt8(offset++)).toBe(1);
    const nameSize = encoded.readUInt16LE(offset);
    offset += 2;
    expect(encoded.toString('utf8', offset, offset + nameSize)).toBe('blueOwner');
    offset += nameSize;
    const codeSize = encoded.readUInt32LE(offset);
    offset += 4;
    expect(encoded.toString('utf8', offset, offset + codeSize)).toBe(cold.source);
    offset += codeSize;
    expect(encoded.readUInt16LE(offset)).toBe(1);
    offset += 2;
    const channelSize = encoded.readUInt16LE(offset);
    offset += 2 + channelSize;
    expect(encoded.readDoubleLE(offset)).toBe(0.75);
    offset += 8;
    expect(encoded.readUInt16LE(offset)).toBe(1);
    offset += 2;
    const stringNameSize = encoded.readUInt16LE(offset);
    offset += 2 + stringNameSize;
    const valueSize = encoded.readUInt16LE(offset);
    offset += 2;
    expect(encoded.toString('utf8', offset, offset + valueSize)).toBe('Écho');
    expect(encoded.length).toBe(offset + valueSize);

    expect(() => encodeMixerRevisionCommand(fence, [[3]], [cold])).toThrow(RangeError);
    expect(() => encodeMixerRevisionCommand(fence, [[2]], [cold, cold])).toThrow(RangeError);
    expect(() =>
      encodeMixerRevisionCommand(
        fence,
        [[2]],
        [
          {
            ...cold,
            numeric: [{ channel: 'gkGain', value: Number.POSITIVE_INFINITY }],
          },
        ],
      ),
    ).toThrow(RangeError);
    expect(() =>
      encodeMixerRevisionCommand(
        fence,
        [[2]],
        [
          {
            ...cold,
            strings: [{ channel: 'gkGain', value: 'conflicting alias' }],
          },
        ],
      ),
    ).toThrow(RangeError);
  });

  it('retains the ready frame and verifies negotiated capacity and frame extension', () => {
    const status = Buffer.alloc(41);
    status.writeUInt8(31, 0);
    status.writeBigUInt64LE(2n, 1);
    status.writeUInt16LE(512, 17);
    status.writeUInt16LE(2048, 19);
    status.writeUInt16LE(128, 21);
    status.writeBigUInt64LE(384n, 23);
    status.writeUInt32LE(48000, 31);
    status.writeUInt16LE(6, 35);
    status.writeUInt16LE(2, 37);
    status.writeUInt16LE(1, 39);
    expect(decodeMixerRevisionStatus(status)).toMatchObject({
      cold: true,
      coldControls: true,
      frame: 384n,
      sampleRate: 48000,
      coldOwned: 6,
      coldReserved: 2,
      draining: 1,
    });
    expect(() => decodeMixerRevisionStatus(status.subarray(0, 35))).toThrow(RangeError);

    const receipt = Buffer.alloc(47);
    receipt.writeUInt8(1, 0);
    receipt.writeBigUInt64LE(fence.engineGeneration, 1);
    receipt.writeBigUInt64LE(fence.baseRevision, 9);
    receipt.writeBigUInt64LE(fence.requestId, 17);
    receipt.writeBigUInt64LE(fence.desiredRevision, 25);
    receipt.writeBigUInt64LE(384n, 33);
    expect(decodeMixerRevisionReceipt(receipt, fence)).toEqual({
      outcome: 'prepared',
      audibleRevision: 4n,
      readyFrame: 384n,
    });
  });
});
