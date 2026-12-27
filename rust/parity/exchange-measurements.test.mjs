import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import test from 'node:test';
import { rate, runApproved, verifyEdits } from './exchange-measurements.mjs';

// Constant stereo PCM16 segments exercise the measurements without any engine.
function signal(seconds, ...segments) {
  const pcm = Buffer.alloc(seconds * rate * 4);
  for (const [start, amplitude] of segments) {
    const sample = Buffer.alloc(2);
    sample.writeInt16LE(amplitude);
    pcm.fill(sample, Math.round(start * rate) * 4);
  }
  return pcm;
}

test('mixed level falls and the delayed voice must return', () => {
  const original = signal(4, [0, 1000]);
  const level = signal(4, [0, 750]);
  const timing = signal(4, [0, 550], [2 / 9, 750]);
  const verify = (...stages) => verifyEdits('mixer.blue', stages);
  verify(original, level, timing);
  assert.throws(() => verify(level, original, timing), /mixed level/);
  assert.throws(() => verify(original, level, level), /before delayed onset/);
  assert.throws(() => verify(original, level, signal(4, [0, 550])), /after delayed onset/);
});

test('held note loses 4 dB and releases later with a silent tail', () => {
  const original = signal(7, [0, 1000], [6, 0]);
  const level = signal(7, [0, 631], [6, 0]);
  const timing = signal(8, [0, 631], [6.62, 580], [6.77, 0]);
  const verify = (...stages) => verifyEdits('blueLiveMidi.blue', stages);
  verify(original, level, timing);
  assert.throws(() => verify(level, original, timing), /level change/);
  assert.throws(() => verify(original, level, level), /delayed sustain/);
  assert.throws(() => verify(original, level, signal(8, [0, 631])), /new release/);
  timing[timing.length - 1] = 1;
  assert.throws(() => verify(original, level, timing), /audible tail/);
});

test('a changed final disk digest blocks the entire render batch', () => {
  const scores = ['original', 'level', 'timing'].map((ts) => ({ ts, rust: ts, node: ts }));
  const hashes = scores.map(({ ts }) => createHash('sha256').update(ts).digest('hex'));
  const plans = ['first', 'last'].map((file) => ({ file, scores: structuredClone(scores) }));
  plans[1].scores[2] = { ts: 'changed', rust: 'changed', node: 'changed' };
  let calls = 0;
  assert.throws(
    () =>
      runApproved(plans, { first: hashes, last: hashes }, () => {
        calls += 1;
      }),
    /last disk CSD changed at stage 2/,
  );
  assert.equal(calls, 0);
});
