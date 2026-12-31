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
  const timing = signal(4, [0, 427], [2 / 9, 750]);
  const returned = signal(4, [0, 427], [0.4, 750]);
  const verify = (a, b, c, d = returned) => verifyEdits('mixer.blue', [a, b, c, d]);
  verify(original, level, timing);
  assert.throws(() => verify(level, original, timing), /mixed level/);
  assert.throws(() => verify(original, level, level), /before delayed onset/);
  assert.throws(() => verify(original, level, signal(4, [0, 550])), /after delayed onset/);
  assert.throws(() => verify(original, level, timing, timing), /onset/);
  assert.throws(() => verify(original, level, timing, signal(4, [0, 427], [0.42, 750])), /onset/);
  const transient = signal(4, [0, 427], [1, 750]);
  transient.writeInt16LE(750, 0.4 * rate * 4);
  assert.throws(() => verify(original, level, timing, transient), /missing voice/);
  returned.writeInt16LE(750, 0.25 * rate * 4 + 2);
  assert.throws(() => verify(original, level, timing), /channel 1 onset/);
});

test('held note loses 4 dB and releases later with a silent tail', () => {
  const original = signal(7, [0, 1000], [6, 0]);
  const level = signal(7, [0, 631], [6, 0]);
  const timing = signal(8, [0, 631], [6.62, 580], [6.77, 0]);
  const returned = signal(8, [0, 631], [6.69, 620], [6.77, 0]);
  const verify = (a, b, c, d = returned) => verifyEdits('blueLiveMidi.blue', [a, b, c, d]);
  verify(original, level, timing);
  assert.throws(() => verify(level, original, timing), /level change/);
  assert.throws(() => verify(original, level, level), /delayed sustain/);
  assert.throws(() => verify(original, level, signal(8, [0, 631])), /new release/);
  assert.throws(() => verify(original, level, timing, timing), /return sustain/);
  const split = signal(8, [0, 631], [6.77, 0]);
  for (let i = 2; i < split.length; i += 4) split.writeInt16LE(timing.readInt16LE(i), i);
  assert.throws(() => verify(original, level, timing, split), /channel 0 return release/);
  for (let i = 0; i < split.length; i += 4) split.writeInt16LE(returned.readInt16LE(i), i);
  assert.throws(() => verify(original, level, timing, split), /channel 1 return sustain/);
  const singleStep = signal(8, [0, 631], [6.62, 630], [6.77, 0]);
  assert.throws(() => verify(original, level, timing, singleStep), /return release/);
  assert.throws(() => verify(original, level, timing, signal(8, [0, 631])), /return release/);
  returned[returned.length - 1] = 1;
  assert.throws(() => verify(original, level, timing), /audible return tail/);
  returned[0] ^= 1;
  assert.throws(() => verify(original, level, timing), /return changed sustain/);
  timing[timing.length - 1] = 1;
  assert.throws(() => verify(original, level, timing), /audible tail/);
});

test('a changed final disk digest or independently altered Rust result blocks all rendering', () => {
  const scores = ['original', 'level', 'timing', 'returned'].map((ts) => ({
    ts,
    rust: ts,
    node: ts,
  }));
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
  plans[1].scores[2] = scores[2];
  plans[1].scores[3] = { ts: 'changed', rust: 'changed', node: 'changed' };
  assert.throws(run, /last disk CSD changed at stage 3/);
  for (const field of ['rust', 'node']) {
    plans[1].scores[3] = { ...scores[3], [field]: 'changed' };
    assert.throws(run, /last (Rust|WASM)/);
  }
  plans[1].scores.pop();
  assert.throws(run);
  assert.equal(calls, 0);
  plans[1].scores.push(scores[3]);
  run();
  assert.equal(calls, 2);
});

test('LineObject edits halve the isolated voices independently', () => {
  const original = signal(21, [0, 1000]);
  const first = signal(21, [0, 500], [18, 1000]);
  const both = signal(21, [0, 500]);
  const returned = signal(21, [0, 500], [18, 250]);
  const verify = (a, b, c, d = returned) => verifyEdits('lineObject2.blue', [a, b, c, d]);
  verify(original, first, both);
  assert.throws(() => verify(original, both, both), /voice 2/);
  assert.throws(() => verify(original, first, first), /gain/);
  assert.throws(() => verify(original, first, signal(21, [0, 500], [18, -500])), /gain/);
  assert.throws(() => verify(original, signal(21, [0, -500], [18, 1000]), both), /gain/);
  assert.throws(() => verify(original, first, both, both), /gain/);
  assert.throws(() => verify(original, first, both, signal(21, [0, 250])), /return changed voice/);
  both.writeInt16LE(900, rate * 4);
  assert.throws(() => verify(original, first, both), /voice 1/);
});

test('PianoRoll edits halve both active channels three times', () => {
  const original = signal(16, [0, 1000]);
  const first = signal(16, [0, 500]);
  const both = signal(16, [0, 250]);
  const returned = signal(16, [0, 125]);
  const verify = (a, b, c, d = returned) => verifyEdits('pianoRoll.blue', [a, b, c, d]);
  verify(original, first, both);
  assert.throws(() => verify(original, first, first), /gain/);
  assert.throws(() => verify(signal(16), signal(16), signal(16)), /gain/);
  assert.throws(() => verify(original, first, signal(16, [0, -250])), /gain/);
  assert.throws(() => verify(original, first, signal(16, [0, 250], [15, 0])), /gain/);
  assert.throws(() => verify(original, first, both, both), /gain/);
  assert.throws(() => verify(original, first, both, signal(16, [0, -125])), /gain/);
  const tail = Buffer.from(both);
  tail.writeInt16LE(252, tail.length - 2);
  assert.throws(() => verify(original, first, tail), /channel 1 gain/);
  tail.writeInt16LE(251, tail.length - 2);
  verify(original, first, tail);
  for (let i = 2; i < both.length; i += 4) both.writeInt16LE(500, i);
  assert.throws(() => verify(original, first, both), /channel 1/);
});
