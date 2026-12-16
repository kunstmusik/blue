import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { describe, expect, it } from 'vite-plus/test';
import { verifyNativeCpu } from '../test-support/device-performance-evidence';
import {
  verifyLiveMixerCapture,
  verifyLiveMixerEdits,
  verifyRoutingApply,
  type LiveMixerDeviceEdit,
} from '../test-support/live-mixer-device-edits';

import { routeGestures } from '../test-support/live-mixer-workload';
function capturedEdits(routing = false): LiveMixerDeviceEdit[] {
  const original = Array.from({ length: 48 }, (_, index) => index);
  const withInsert = [...original, 48];
  const afterRemoval = withInsert.slice(1);
  const authoredRevisions = [14, 17, 19, 20, 22];
  return (
    routing
      ? routeGestures.map(() => original)
      : [original, withInsert, afterRemoval, withInsert, afterRemoval]
  ).map((effects, index) => {
    const requestId = String(10 + index);
    const desiredRevision = String(routing ? 14 + index : authoredRevisions[index]);
    const audibleRevision = String(3 + index);
    const sampleFrame = String(48000 + index * 64);
    const order = 1;
    const chains = [effects, [1024]];
    return {
      schemaVersion: 1,
      gesture: routing ? routeGestures[index] : undefined,
      documentId: 'fixture',
      engineGeneration: '3',
      requestId,
      desiredRevision,
      baseRevision: String(2 + index),
      audibleRevision,
      requestNs: String(10 + index),
      readyNs: String(50 + index),
      completionNs: String(420 + index),
      readyFrame: String(Number(sampleFrame) - 64),
      sampleFrame,
      order,
      outcome: 'applied',
      chains,
      owners: [
        ...withInsert.map((token) => ({ id: 'effect-' + token, kind: 'effect' as const, token })),
        { id: 'send', kind: 'send' as const, token: 1024 },
      ],
      resources: {
        frame: String(Number(sampleFrame) + 128),
        audibleRevision,
        draining: effects === afterRemoval ? 1 : 0,
        snapshot: {
          documentId: 'fixture',
          activeOwners: effects.length,
          highWater: 49,
          residentOwners: 48,
          released: '0',
          lastApplied: { requestId, desiredRevision, sampleFrame, order },
          chains,
        },
      },
    };
  });
}

describe('live Mixer device evidence', () => {
  it('checks the Windows performing-thread clock, exact frame window and elapsed CPU', () => {
    const directory = mkdtempSync(join(tmpdir(), 'blue-perform-cpu-'));
    const file = join(directory, 'perform-cpu.json');
    const observation = {
      cpuClock: 'GetThreadTimes',
      sampleRate: 48000,
      ksmps: 64,
      steadyStartFrame: 24576,
      steadyEndFrame: 73728,
      steadyThreadCpuNs: '6358200',
    };
    const captured = {
      clock: 'GetThreadTimes',
      sampleRate: 48000,
      ksmps: 64,
      requestedStartFrame: 24576,
      requestedEndFrame: 73728,
      complete: true,
      samples: [
        { frame: 24576, threadCpuNs: '1000000' },
        { frame: 73728, threadCpuNs: '7358200' },
      ],
    };
    try {
      writeFileSync(file, JSON.stringify(captured));
      expect(() => verifyNativeCpu(file, observation, 'win32')).not.toThrow();
      expect(() =>
        verifyNativeCpu(file, { ...observation, steadyThreadCpuNs: '6358100' }, 'win32'),
      ).toThrow(/CPU interval/);
      expect(() => verifyNativeCpu(file, { ...observation, cpuClock: 'elapsed' }, 'win32')).toThrow(
        /observed window/,
      );
      writeFileSync(
        file,
        JSON.stringify({
          ...captured,
          samples: [captured.samples[0], { ...captured.samples[1], frame: 73728 + 64 }],
        }),
      );
      expect(() => verifyNativeCpu(file, observation, 'win32')).toThrow(/observed frames/);
    } finally {
      rmSync(directory, { recursive: true, force: true });
    }
  });

  it('compares every frame through the recorded endpoint when the stock Score includes a longer tail', () => {
    const audio = (...samples: number[]) => ({
      sampleRate: 48_000,
      channels: 2,
      samples: Float64Array.from(samples),
    });
    const fullScore = audio(0.1, -0.2, 0.3, -0.4, 0.5, -0.6);
    const stopped = audio(0.1, -0.2, 0.3, -0.4);
    expect(() => verifyLiveMixerCapture(fullScore, stopped, 2)).not.toThrow();
    expect(() => verifyLiveMixerCapture(stopped, stopped, 3)).toThrow(/endpoint/);
    expect(() => verifyLiveMixerCapture(stopped, fullScore, 3)).toThrow(/frame counts/);
    expect(() => verifyLiveMixerCapture(fullScore, fullScore, 2)).toThrow(/endpoint/);
    expect(() => verifyLiveMixerCapture(fullScore, audio(0.1, -0.2, 0.3, 0), 2)).toThrow(
      /frame 1, channel 1/,
    );
  });

  it('accepts native edits with skipped history revisions and a later resource observation of the same edit', () => {
    const rows = capturedEdits();
    const result = verifyLiveMixerEdits(rows, '3', 47000, 64);
    expect(result.rows).toEqual(rows);
    expect(result.readyToAppliedFrames).toEqual([64, 64, 64, 64, 64]);
  });

  it('requires ordered Room routing receipts from one generation through fresh Undo', () => {
    const rows = capturedEdits(true);
    const apply = {
      gesture: 'apply',
      target: 1,
      outcome: 'applied' as const,
      sourceSha256: 'digest',
      generation: '3',
      documentId: 'fixture',
      documentRevision: '12',
      requestId: '6',
      baseRevision: '0',
      appliedRevision: '1',
      expectedVersion: '2',
      appliedVersion: '2',
      requestNs: '15',
      readyNs: '55',
      completionNs: '400',
      frame: 48128,
      firstEligibleFrame: 48128,
      order: 0,
    };
    expect(verifyRoutingApply(rows, apply, 'digest', 52544, 64).applied).toHaveLength(1);
    expect(() =>
      verifyRoutingApply(rows, { ...apply, documentId: 'stale' }, 'digest', 52544, 64),
    ).toThrow();
    expect(() =>
      verifyRoutingApply(rows, { ...apply, requestNs: '450' }, 'digest', 52544, 64),
    ).toThrow();
    expect(() => verifyRoutingApply(rows, apply, 'wrong', 52544, 64)).toThrow();
    const check = () => verifyLiveMixerEdits(rows, '3', 47000, 64, true);
    expect(check().rows).toHaveLength(7);
    rows[1]!.gesture = 'undo-remove';
    expect(check).toThrow();
    rows[1]!.gesture = 'retarget';
    rows[4]!.engineGeneration = '4';
    expect(check).toThrow();
    rows[4]!.engineGeneration = '3';
    rows.pop();
    expect(check).toThrow();
  });
  it('rejects a declined edit, a stale base, and a snapshot of another adopted request', () => {
    const declined = capturedEdits();
    declined[2]!.outcome = 'rejected';
    expect(() => verifyLiveMixerEdits(declined, '3', 47000, 64)).toThrow();
    const stale = capturedEdits();
    stale[2]!.baseRevision = stale[0]!.audibleRevision;
    expect(() => verifyLiveMixerEdits(stale, '3', 47000, 64)).toThrow();
    const preempted = capturedEdits();
    preempted[0]!.resources = preempted[1]!.resources;
    expect(() => verifyLiveMixerEdits(preempted, '3', 47000, 64)).toThrow(/resource and routing/);
  });
});
