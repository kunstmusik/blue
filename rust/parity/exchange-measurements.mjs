// Pure checks shared by the optional engine run and ordinary synthetic tests.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';

export const rate = 44_100;

// Check the entire batch before the first renderer call, including the last WASM return.
export function runApproved(plans, approved, render) {
  assert.deepEqual(
    plans.map(({ file }) => file),
    Object.keys(approved),
  );
  for (const { file, scores } of plans) {
    assert.equal(scores.length, 4);
    assert.equal(approved[file].length, scores.length);
    for (const [stage, { ts, rust, node }] of scores.entries()) {
      assert.equal(
        createHash('sha256').update(ts).digest('hex'),
        approved[file][stage],
        file + ' disk CSD changed at stage ' + stage + '. Review before running.',
      );
      if (stage) {
        assert.equal(rust, ts, file + ' Rust');
        assert.equal(node, ts, file + ' WASM');
      }
    }
  }
  for (const plan of plans) render(plan);
}

function window(pcm, start, end) {
  return pcm.subarray(Math.round(start * rate) * 4, Math.round(end * rate) * 4);
}

function rms(pcm, start, end, channel) {
  const samples = window(pcm, start, end);
  let energy = 0;
  const stride = channel === undefined ? 2 : 4;
  for (let i = (channel ?? 0) * 2; i < samples.length; i += stride)
    energy += samples.readInt16LE(i) ** 2;
  return Math.sqrt(energy / (samples.length / stride));
}

// Compare each active channel independently. Tolerate PCM16 rounding.
function halfGain(a, b) {
  assert.equal(b.length, a.length);
  for (const channel of [0, 1]) {
    let input = 0;
    let output = 0;
    for (let i = channel * 2; i < a.length; i += 4) {
      const sample = a.readInt16LE(i);
      const edited = b.readInt16LE(i);
      // Each render quantizes independently. Allow one PCM16 step after halving.
      if (Math.abs(edited - sample / 2) > 1)
        assert.fail(
          `channel ${channel} gain at window frame ${Math.floor(i / 4)}: ${sample} to ${edited}`,
        );
      input += sample ** 2;
      output += edited ** 2;
    }
    const gain = Math.sqrt(output / input);
    assert.ok(Math.abs(gain - 0.5) < 0.005, 'channel ' + channel + ' gain ' + gain);
  }
}

// Only the sibling changes level between the two simultaneous mixes. Their
// difference isolates (1 - gain) times that voice, including the linear reverb.
// Remove the quieter sibling from each delayed mix to locate voice 1.
function mixerOnset(original, level, pcm, channel, start) {
  const gain = 10 ** (-4 / 20);
  const scale = gain / (1 - gain);
  let onset;
  let active = 0;
  for (let i = channel * 2; i < 0.5 * rate * 4; i += 4) {
    const sibling = (original.readInt16LE(i) - level.readInt16LE(i)) * scale;
    // Allow five PCM16 steps for the three independently quantized signals.
    if (Math.abs(pcm.readInt16LE(i) - sibling) > 5) {
      onset ??= Math.floor(i / 4) / rate;
      active++;
    }
  }
  // The triangle fades in. Require sustained activity beyond the first crossing.
  assert.ok(onset >= start && onset < start + 0.01, 'channel ' + channel + ' onset ' + onset);
  assert.ok(active > 0.05 * rate, 'channel ' + channel + ' missing voice');
  return onset;
}

export function verifyEdits(file, [original, level, timing, returned]) {
  if (file === 'lineObject2.blue') {
    // Only voice 1 plays before 3.1875 seconds. Only voice 2 remains after 18.
    halfGain(window(original, 0.25, 3), window(level, 0.25, 3));
    assert.ok(window(original, 18, 20).equals(window(level, 18, 20)), 'voice 2 changed early');
    halfGain(window(level, 18, 20), window(timing, 18, 20));
    assert.ok(window(level, 0.25, 3).equals(window(timing, 0.25, 3)), 'voice 1 changed again');
    halfGain(window(timing, 18, 20), window(returned, 18, 20));
    assert.ok(window(timing, 0.25, 3).equals(window(returned, 0.25, 3)), 'return changed voice 1');
    return;
  }
  if (file === 'pianoRoll.blue') {
    // The horn and the stereo pass-through each halve the signal.
    halfGain(original, level);
    halfGain(level, timing);
    halfGain(timing, returned);
    return;
  }
  if (file === 'mixer.blue') {
    // Only one of two simultaneous voices loses 4 dB. The other now starts at 2/9 s.
    const gain = rms(level, 0, 2) / rms(original, 0, 2);
    const early = rms(timing, 0.05, 0.2) / rms(level, 0.05, 0.2);
    const late = rms(timing, 1, 1.5) / rms(level, 1, 1.5);
    assert.ok(gain > 0.6 && gain < 0.9, 'mixed level ratio ' + gain);
    assert.ok(early > 0.4 && early < 0.85, 'before delayed onset ' + early);
    assert.ok(late > 0.9 && late < 1.1, 'after delayed onset ' + late);
    // Halving p3 rescales the placement. Voice 1 now enters at 0.4 s, still ending at 2 s.
    const onsets = [0, 1].map((channel) => ({
      channel,
      timing: mixerOnset(original, level, timing, channel, 2 / 9),
      returned: mixerOnset(original, level, returned, channel, 0.4),
    }));
    const recovered = rms(returned, 1, 1.5) / rms(timing, 1, 1.5);
    assert.ok(recovered > 0.9 && recovered < 1.1, 'return missing voice ' + recovered);
    return { onsets };
  }
  assert.equal(file, 'blueLiveMidi.blue');
  // The held note moves its release from 4.765625 to ~6.61748 s.
  const held = rms(level, 1, 4);
  const db = 20 * Math.log10(held / rms(original, 1, 4));
  assert.ok(Math.abs(db + 4) < 0.1, 'held note level change in dB ' + db);
  assert.ok(window(level, 0, 4.75).equals(window(timing, 0, 4.75)), 'early change');
  assert.equal(rms(level, 6.3, 6.6), 0, 'previous release');
  const sustain = rms(timing, 6.3, 6.6) / held;
  const release = rms(timing, 6.7, 6.76) / held;
  assert.ok(sustain > 0.95 && sustain < 1.05, 'delayed sustain ' + sustain);
  assert.ok(release > 0.8 && release < 0.96, 'new release ' + release);
  // The voice outlives BlueMixer (6.765625 s), but its remaining frames are silent.
  assert.ok(!timing.subarray(7 * rate * 4).some(Boolean), 'audible tail after mixer');
  // Shortening the negative event moves its scaled start to 6.688702 s.
  assert.ok(window(timing, 0, 6.61).equals(window(returned, 0, 6.61)), 'return changed sustain');
  const lanes = [0, 1].map((channel) => {
    const baseline = rms(level, 1, 4, channel);
    const old = rms(timing, 6.64, 6.68, channel) / baseline;
    const maintained = rms(returned, 6.64, 6.68, channel) / baseline;
    const prior = rms(timing, 6.7, 6.76, channel) / baseline;
    const later = rms(returned, 6.7, 6.76, channel) / baseline;
    // The edited note still sustains across the previous release, then
    // decays before the mixer ends. Check both windows on each channel.
    assert.ok(
      maintained > 0.98 && maintained < 1.05 && maintained > old * 1.015,
      'channel ' + channel + ' return sustain ' + maintained,
    );
    assert.ok(
      later > prior * 1.04 && later > 0.95 && later < 0.99 && later < maintained * 0.99,
      'channel ' + channel + ' return release ' + later,
    );
    return { channel, old, maintained, prior, later };
  });
  assert.ok(!returned.subarray(7 * rate * 4).some(Boolean), 'audible return tail');
  return { lanes };
}
