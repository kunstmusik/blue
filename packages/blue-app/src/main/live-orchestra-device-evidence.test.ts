import { describe, expect, it } from 'vite-plus/test';
import type { DriverTrace } from '../test-support/device-performance-evidence';
import {
  verifyOrchestraDeviceEdits,
  verifyOrchestraDriver,
  type OrchestraDeviceEdit,
  type OrchestraDeviceGesture,
} from '../test-support/live-orchestra-device-evidence';

const body = 'a'.repeat(64);
const expected: OrchestraDeviceGesture[] = [
  { gesture: 'apply', outcome: 'applied', target: 2, sourceSha256: body },
  { gesture: 'invalid', outcome: 'compile-failure', target: 2 },
  { gesture: 'undo', outcome: 'applied', target: 2, sourceSha256: body, restores: 'startup' },
];

function editRows(): OrchestraDeviceEdit[] {
  const common = {
    generation: '27',
    documentId: 'project',
    target: 2,
    requestNs: '1000',
    completionNs: '2000',
  } as const;
  return [
    {
      ...common,
      gesture: 'apply',
      outcome: 'applied',
      requestId: '1',
      documentRevision: '4',
      baseRevision: '0',
      appliedRevision: '1',
      expectedVersion: '9',
      appliedVersion: '9',
      sourceSha256: body,
      readyNs: '1500',
      firstEligibleFrame: 128,
      frame: 128,
      order: 0,
    },
    {
      ...common,
      requestNs: '3000',
      completionNs: '4000',
      gesture: 'invalid',
      outcome: 'compile-failure',
      requestId: '2',
      documentRevision: '8',
      baseRevision: '1',
      appliedRevision: '1',
      expectedVersion: '11',
      appliedVersion: '9',
    },
    {
      ...common,
      requestNs: '5000',
      readyNs: '5500',
      completionNs: '6000',
      gesture: 'undo',
      outcome: 'applied',
      requestId: '4',
      documentRevision: '12',
      baseRevision: '1',
      appliedRevision: '2',
      expectedVersion: '1',
      appliedVersion: '1',
      sourceSha256: body,
      firstEligibleFrame: 256,
      frame: 256,
      order: 1,
    },
  ];
}

function driver(): DriverTrace {
  return {
    rawTrace: 'raw.trace',
    complete: true,
    droppedEvents: 0,
    anchors: [
      { deviceFrame: '4096', nativeFrame: '0', evidence: 'start pulse' },
      { deviceFrame: '4352', nativeFrame: '256', evidence: 'end pulse' },
    ],
    callbacks: [0, 1, 2, 3].map((index) => {
      const time = 100000 + index * 1333333;
      return {
        deviceFrame: String(4096 + index * 64),
        frames: 64,
        deviceTimestampNs: String(time),
        callbackStartNs: String(time + 2),
        callbackEndNs: String(time + 10),
        deadlineNs: String(time + 1333333),
        xruns: 0,
        discontinuities: 0,
      };
    }),
  };
}

describe('Orchestra physical evidence validation', () => {
  it('accepts nonconsecutive document revisions independently of the audible revision fence', () => {
    const result = verifyOrchestraDeviceEdits(editRows(), expected, '27', '1', 384, 64);
    expect(result.applied.map(({ frame }) => frame)).toEqual([128, 256]);
    expect(result.preparationMs).toEqual([0.0005, 0.0005]);
  });

  it('rejects wrong definition IDs and a refused edit that changes the audible version', () => {
    for (const index of [0, 1, 2]) {
      const rows = editRows();
      rows[index]!.appliedVersion = '222';
      expect(() => verifyOrchestraDeviceEdits(rows, expected, '27', '1', 384, 64)).toThrow(
        /version/i,
      );
    }
  });

  it('rejects missing receipts, wrong block adoption and stale generations', () => {
    const rows = editRows();
    expect(() => verifyOrchestraDeviceEdits(rows.slice(1), expected, '27', '1', 384, 64)).toThrow(
      /receipt/i,
    );
    rows[0]!.frame = 192;
    expect(() => verifyOrchestraDeviceEdits(rows, expected, '27', '1', 384, 64)).toThrow(
      /eligible block/i,
    );
    rows[0]!.generation = '26';
    expect(() => verifyOrchestraDeviceEdits(rows, expected, '27', '1', 384, 64)).toThrow(
      /generation/i,
    );
  });

  it('fails missing device frames and callbacks after the deadline', () => {
    expect(verifyOrchestraDriver(driver(), 48000, 64, 256).missed).toBe(0);
    const missing = driver();
    missing.callbacks.splice(1, 1);
    expect(() => verifyOrchestraDriver(missing, 48000, 64, 256)).toThrow(/continuity/i);
    const late = driver();
    late.callbacks[1]!.callbackEndNs = String(BigInt(late.callbacks[1]!.deadlineNs) + 1n);
    expect(() => verifyOrchestraDriver(late, 48000, 64, 256)).toThrow(/deadline/i);
  });
});
