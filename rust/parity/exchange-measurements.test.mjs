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

test('a changed final disk digest or independently altered Rust result blocks all rendering', () => {
  const scores = ['original', 'level', 'timing'].map((ts) => ({ ts, rust: ts, node: ts }));
  const hashes = scores.map(({ ts }) => createHash('sha256').update(ts).digest('hex'));
  const plans = ['first', 'last'].map((file) => ({ file, scores: structuredClone(scores) }));
  let calls = 0;
  const run = () =>
    runApproved(plans, { first: hashes, last: hashes }, () => {
      calls += 1;
    });
  plans[1].scores[2] = { ts: 'changed', rust: 'changed', node: 'changed' };
  assert.throws(run, /last disk CSD changed at stage 2/);
  plans[1].scores[2] = { ...scores[2], rust: 'changed' };
  assert.throws(run, /last Rust/);
  plans[1].scores[2] = { ...scores[2], node: 'changed' };
  assert.throws(run, /last WASM/);
  assert.equal(calls, 0);
});

test('LineObject edits halve the isolated voices independently', () => {
  const original = signal(21, [0, 1000]);
  const first = signal(21, [0, 500], [18, 1000]);
  const both = signal(21, [0, 500]);
  const verify = (...stages) => verifyEdits('lineObject2.blue', stages);
  verify(original, first, both);
  assert.throws(() => verify(original, both, both), /voice 2/);
  assert.throws(() => verify(original, first, first), /gain/);
  assert.throws(() => verify(original, first, signal(21, [0, 500], [18, -500])), /gain/);
  assert.throws(() => verify(original, signal(21, [0, -500], [18, 1000]), both), /gain/);
  both.writeInt16LE(900, rate * 4);
  assert.throws(() => verify(original, first, both), /voice 1/);
});

test('PianoRoll edits halve both active channels twice', () => {
  const original = signal(16, [0, 1000]);
  const first = signal(16, [0, 500]);
  const both = signal(16, [0, 250]);
  const verify = (...stages) => verifyEdits('pianoRoll.blue', stages);
  verify(original, first, both);
  assert.throws(() => verify(original, first, first), /gain/);
  assert.throws(() => verify(signal(16), signal(16), signal(16)), /gain/);
  assert.throws(() => verify(original, first, signal(16, [0, -250])), /gain/);
  assert.throws(() => verify(original, first, signal(16, [0, 250], [15, 0])), /gain/);
  const tail = Buffer.from(both);
  tail.writeInt16LE(252, tail.length - 2);
  assert.throws(() => verify(original, first, tail), /channel 1 gain/);
  tail.writeInt16LE(251, tail.length - 2);
  verify(original, first, tail);
  for (let i = 2; i < both.length; i += 4) both.writeInt16LE(500, i);
  assert.throws(() => verify(original, first, both), /channel 1/);
});
