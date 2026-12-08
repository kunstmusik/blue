import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { describe, expect, it } from 'vite-plus/test';
import { verifyNativeCpu } from '../test-support/device-performance-evidence';
import {
  verifyLiveMixerCapture,
  verifyLiveMixerEdits,
  type LiveMixerDeviceEdit,
} from '../test-support/live-mixer-device-edits';

function capturedEdits(): LiveMixerDeviceEdit[] {
  const original = Array.from({ length: 48 }, (_, index) => index);
  const withInsert = [...original, 48];
  const afterRemoval = withInsert.slice(1);
  const authoredRevisions = [14, 17, 19, 20, 22];
  return [original, withInsert, afterRemoval, withInsert, afterRemoval].map((effects, index) => {
    const requestId = String(10 + index);
    const desiredRevision = String(authoredRevisions[index]);
    const audibleRevision = String(3 + index);
    const sampleFrame = String(48000 + index * 64);
    const order = 1;
    const chains = [effects, [1024]];
    return {
      schemaVersion: 1,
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

  it('compares a manually stopped Score from frame zero through the full recorded endpoint', () => {
    const audio = (...samples: number[]) => ({
      sampleRate: 48_000,
      channels: 2,
      samples: Float64Array.from(samples),
    });
    const fullScore = audio(0.1, -0.2, 0.3, -0.4, 0.5, -0.6);
    const stopped = audio(0.1, -0.2, 0.3, -0.4);
    expect(() => verifyLiveMixerCapture(fullScore, stopped, 2, true)).not.toThrow();
    expect(() => verifyLiveMixerCapture(stopped, stopped, 3, true)).toThrow(/endpoint/);
    expect(() => verifyLiveMixerCapture(stopped, fullScore, 3, true)).toThrow(/frame counts/);
    expect(() => verifyLiveMixerCapture(fullScore, stopped, 2, false)).toThrow(/frame counts/);
    expect(() => verifyLiveMixerCapture(fullScore, audio(0.1, -0.2, 0.3, 0), 2, true)).toThrow(
      /frame 1, channel 1/,
    );
  });

  it('accepts native edits with skipped history revisions and a later resource observation of the same edit', () => {
    const rows = capturedEdits();
    const result = verifyLiveMixerEdits(rows, '3', 47000, 64);
    expect(result.rows).toEqual(rows);
    expect(result.readyToAppliedFrames).toEqual([64, 64, 64, 64, 64]);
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
