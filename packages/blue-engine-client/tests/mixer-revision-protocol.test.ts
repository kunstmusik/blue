import { describe, expect, it } from 'vite-plus/test';
import {
  decodeMixerRevisionReceipt,
  decodeMixerRevisionStatus,
  encodeMixerNumberWrite,
  encodeMixerRevisionCommand,
  encodeMixerStringWrite,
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

  it('preserves the bypass bit and validates unique effect ownership across both states', () => {
    const tagged = 0x8000 | 17;
    expect(encodeMixerRevisionCommand(fence, [[tagged]]).readUInt16LE(48)).toBe(tagged);
    expect(() => encodeMixerRevisionCommand(fence, [[tagged], [17]])).toThrow(RangeError);
    expect(() => encodeMixerRevisionCommand(fence, [[0x8400]])).toThrow(RangeError);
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

  it('opts in to a failed cold owner and validates the reported slot', () => {
    const cold = [{ slot: 4, stereo: true, opcode: 'BlueTest', source: 'effect code' }];
    const original = encodeMixerRevisionCommand(fence, [[4]], cold);
    expect(encodeMixerRevisionCommand(fence, [[4]], cold, true)).toEqual(
      Buffer.concat([original, Buffer.from([1])]),
    );
    expect(encodeMixerRevisionCommand(fence, [[4]], [], true)).toEqual(
      encodeMixerRevisionCommand(fence, [[4]]),
    );

    const detail = Buffer.from('illegal delay time');
    const receipt = Buffer.concat([Buffer.alloc(47), detail]);
    receipt.writeUInt8(7, 0);
    receipt.writeBigUInt64LE(2n, 1);
    receipt.writeBigUInt64LE(4n, 9);
    receipt.writeBigUInt64LE(7n, 17);
    receipt.writeBigUInt64LE(8n, 25);
    receipt.writeUInt16LE(detail.length, 45);
    expect(decodeMixerRevisionReceipt(receipt, fence)).toEqual({
      outcome: 'failed',
      audibleRevision: 4n,
      detail: 'illegal delay time',
    });
    receipt.writeUInt32LE(5, 41);
    expect(decodeMixerRevisionReceipt(receipt, fence)).toEqual({
      outcome: 'failed',
      audibleRevision: 4n,
      failedColdSlot: 4,
      detail: 'illegal delay time',
    });
    receipt.writeUInt8(5, 0);
    expect(() => decodeMixerRevisionReceipt(receipt, fence)).toThrow(RangeError);
    receipt.writeUInt8(7, 0);
    receipt.writeUInt32LE(1025, 41);
    expect(() => decodeMixerRevisionReceipt(receipt, fence)).toThrow(RangeError);
  });

  it('keeps transient bank capacity separate from the session compiler limit', () => {
    const cold = [{ slot: 4, stereo: true, opcode: 'BlueTest', source: 'effect code' }];
    expect(encodeMixerRevisionCommand(fence, [[4]], cold, true, true).at(-1)).toBe(3);
    const receipt = Buffer.alloc(47);
    receipt.writeUInt8(8, 0);
    receipt.writeBigUInt64LE(2n, 1);
    receipt.writeBigUInt64LE(4n, 9);
    receipt.writeBigUInt64LE(7n, 17);
    receipt.writeBigUInt64LE(8n, 25);
    expect(decodeMixerRevisionReceipt(receipt, fence)).toEqual({
      outcome: 'capacity',
      audibleRevision: 4n,
    });
    receipt.writeUInt32LE(1 << 16, 41);
    expect(decodeMixerRevisionReceipt(receipt, fence)).toEqual({
      outcome: 'capacity',
      audibleRevision: 4n,
      capacityReason: 'processor-slots',
    });
    receipt.writeUInt32LE((2 << 16) | 5, 41);
    expect(decodeMixerRevisionReceipt(receipt, fence)).toEqual({
      outcome: 'capacity',
      audibleRevision: 4n,
      capacityReason: 'compiler-budget',
      failedColdSlot: 4,
    });
    receipt.writeUInt32LE(3 << 16, 41);
    expect(() => decodeMixerRevisionReceipt(receipt, fence)).toThrow(RangeError);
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

  it('decodes the warm native graph and its last apply separately from the authored revision', () => {
    const warm = Buffer.alloc(41);
    warm.writeUInt8(7 | 32 | 64 | 128, 0);
    warm.writeBigUInt64LE(2n, 1);
    warm.writeBigUInt64LE(5n, 9);
    warm.writeUInt16LE(512, 17);
    warm.writeUInt16LE(2048, 19);
    warm.writeUInt16LE(128, 21);
    warm.writeBigUInt64LE(512n, 23);
    warm.writeUInt32LE(48000, 31);
    warm.writeUInt16LE(1, 39);
    const snapshot = Buffer.from(
      '01000300020002000000000000000a0070726f6a6563743a3432' +
        '07000000000000000d0000000000000080010000000000000200000002000100020001000004',
      'hex',
    );
    const encoded = Buffer.concat([warm, snapshot]);
    expect(decodeMixerRevisionStatus(encoded)).toMatchObject({
      cold: false,
      stringControls: true,
      audibleRevision: 5n,
      frame: 512n,
      draining: 1,
      snapshot: {
        activeOwners: 1,
        highWater: 3,
        residentOwners: 2,
        released: 2n,
        documentId: 'project:42',
        lastApplied: { requestId: 7n, desiredRevision: 13n, sampleFrame: 384n, order: 2 },
        chains: [[2], [1024]],
      },
    });
    expect(() => decodeMixerRevisionStatus(encoded.subarray(0, -1))).toThrow(RangeError);
    const bypassed = Buffer.from(encoded);
    bypassed.writeUInt16LE(0x8002, bypassed.length - 6);
    // Retained bypass slots are present in the chain but no longer active.
    expect(() => decodeMixerRevisionStatus(bypassed)).toThrow(RangeError);
    bypassed.writeUInt16LE(0, warm.length);
    expect(decodeMixerRevisionStatus(bypassed).snapshot?.chains).toEqual([[0x8002], [1024]]);
    bypassed.writeUInt16LE(2, bypassed.length - 2);
    expect(() => decodeMixerRevisionStatus(bypassed)).toThrow(RangeError);
    const duplicateToken = Buffer.from(encoded);
    duplicateToken.writeUInt16LE(2, duplicateToken.length - 2);
    expect(() => decodeMixerRevisionStatus(duplicateToken)).toThrow(RangeError);
    const futureApply = Buffer.from(encoded);
    futureApply.writeBigUInt64LE(513n, warm.length + 16 + fence.documentId.length + 16);
    expect(() => decodeMixerRevisionStatus(futureApply)).toThrow(RangeError);

    const budget = Buffer.alloc(16);
    budget.writeUInt32LE(42, 0);
    budget.writeUInt32LE(1024, 4);
    budget.writeUInt32LE(12_360, 8);
    budget.writeUInt32LE(16 * 1024 * 1024, 12);
    const withBudget = Buffer.concat([encoded, budget]);
    expect(decodeMixerRevisionStatus(withBudget).snapshot).toMatchObject({
      compilerProgramsUsed: 42,
      maxCompilerPrograms: 1024,
      compiledSourceBytes: 12_360,
      maxCompiledSourceBytes: 16 * 1024 * 1024,
    });
    expect(() => decodeMixerRevisionStatus(withBudget.subarray(0, -1))).toThrow(RangeError);
    withBudget.writeUInt32LE(1025, encoded.length);
    expect(() => decodeMixerRevisionStatus(withBudget)).toThrow(RangeError);
  });

  it('fences private string and numeric writes with the adopted token and alias', () => {
    const target = { fence, token: 24, channel: 'gSBlueLocal' };
    const string = encodeMixerStringWrite({ ...target, value: 'Écho' });
    const header = encodeMixerRevisionCommand(fence);
    expect(string.subarray(0, header.length)).toEqual(header);
    expect(string.subarray(header.length).toString('hex')).toBe(
      '18000b006753426c75654c6f63616c0500c38963686f',
    );
    const numeric = encodeMixerNumberWrite({ ...target, channel: 'gkBlueLocal', value: -0.5 });
    expect(numeric.subarray(0, header.length)).toEqual(header);
    expect(numeric.readDoubleLE(numeric.length - 8)).toBe(-0.5);
    expect(() => encodeMixerStringWrite({ ...target, value: 'x'.repeat(4097) })).toThrow(
      RangeError,
    );
    expect(() => encodeMixerStringWrite({ ...target, value: 'x\0y' })).toThrow(RangeError);
    expect(() => encodeMixerNumberWrite({ ...target, value: Infinity })).toThrow(RangeError);
    expect(() => encodeMixerStringWrite({ ...target, token: 1024, value: '' })).toThrow(RangeError);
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
