import { expect } from 'vite-plus/test';
import { orchestraTestBodies } from '../../../blue-data/src/blue-data/live-orchestra-test-fixtures';

// The fixture uses binary fractions for both the note levels and every
// revision's gain. Keep the sustained lead entirely on the other channel so
// the right-channel sum can be checked exactly without a tolerance.
export function verifyPercussion(
  pcm: Buffer,
  origin: number,
  end: number,
  clips: boolean,
  changes: readonly { frame: string; body: string; publicId: number }[],
) {
  const quantum = 64;
  const period = (clips ? 64 : 240) * quantum;
  // [onset block, duration in blocks, amplitude] in the authored score.
  const attacks = clips
    ? ([
        [0, 5, 0.625],
        [17, 7, -0.125],
      ] as const)
    : ([
        [0, 8, 0.125],
        [127, 5, -0.25],
        [128, 4, 0.375],
        [160, 11, 0.125],
      ] as const);
  const expected = new Float64Array(end);
  let next = 0;
  let level = 0.125;
  const versions = changes.map(({ frame, body, publicId }, i) => {
    const gain = i % 2 === 1 ? 0.125 : -(i / 2 + 1) / 512;
    expect(publicId).toBe(1);
    expect(body).toBe(orchestraTestBodies.drums.replace('0.125', String(gain)));
    return { frame: Number(frame), gain };
  });
  for (let cycle = origin; cycle < end; cycle += period) {
    for (const [start, blocks, amplitude] of attacks) {
      const at = cycle + start * quantum;
      if (at >= end) break;
      while (next < versions.length && versions[next]!.frame <= at) level = versions[next++]!.gain;
      for (let f = at; f < Math.min(end, at + blocks * quantum); f++)
        expected[f]! += amplitude * level;
    }
  }
  const compare = (samples: Float64Array) => {
    for (let f = 0; f < end; f++) {
      const actual = pcm.readDoubleLE(16 + f * 16 + 8);
      if (actual !== samples[f])
        throw new Error(
          'Drum mismatch at frame ' + f + ' expected ' + samples[f] + ' received ' + actual,
        );
    }
  };
  compare(expected);
  const attack = expected.findIndex((v) => v !== 0);
  expect(attack).toBeGreaterThanOrEqual(0);
  expected.fill(0, attack, attack + quantum);
  expect(() => compare(expected)).toThrow('Drum mismatch at frame ' + attack + ' ');
}
