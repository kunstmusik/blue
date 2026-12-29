// Reviewed Welcome study only. The renderer sees just the pinned inputs,
// in a fresh directory with a private home and no requested audio device.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { isAbsolute, join } from 'node:path';
import { measureOffline } from './welcome-offline.mjs';
import { renderPcm } from './offline-pcm.mjs';

const sha = (bytes) => createHash('sha256').update(bytes).digest('hex');
const approved = {
  recording: 'a7d79e607a5c0619def7152e3fc17cf0147ea26a65d616acdc7057c4c31427e3',
  original: [
    '1a23b13d3d55fa85ac6cd4ce01896cb0d56d33003e6577c186ed0e2192b88eb1',
    'a8aab402f4739f2bd97b95a106d437ed1e1dcc6325470f54fb279ef79170b67e',
  ],
  edited: [
    'b2e01321c2594d78ecb939e134cf531f05334d0dfd4d94d8fe773b392c5973e5',
    'c2a0f8ee98bc274f777771c320148bd223b8bb5d220ae801af836d47c831bcbc',
  ],
};
const rate = 44_100;
const block = 64;
const frame = (seconds) => Math.round(seconds * rate);

// At 120 BPM beat 2 falls at 1s, then each beat takes a second.
// Check both sides against the score before comparing them to one another.
function measure(pcm, edited) {
  const events = [
    [0.25, 0.5, 440],
    [1, 1.5, 440 * 2 ** (7 / 12)],
    [2, 2.125, 550],
    ...(edited ? [[2.25, 2.375, 550]] : []),
    [2.5, 2.625, 550],
    [3, 3.5, 880],
  ];
  const frames = pcm.length / 4;
  assert.equal(frames, 154368);
  const sample = (i, ch) => pcm.readInt16LE(4 * i + 2 * ch);
  let cursor = 0;
  const observations = [];
  for (const [start, end, pitch] of events) {
    const first = frame(start);
    const limit = frame(end);
    for (; cursor < first - block; cursor++) {
      for (const ch of [0, 1])
        assert.ok(Math.abs(sample(cursor, ch)) <= 1, 'unexpected audio at frame ' + cursor);
    }
    const channels = [0, 1].map((ch) => {
      let attack = first - block;
      while (attack < limit && Math.abs(sample(attack, ch)) <= 50) attack++;
      assert.ok(Math.abs(attack - first) <= block + 1, 'onset ' + attack);
      // Require sustained sound up to the release. Check pitch and level
      // in 80 ms windows at both ends, leaving 10 ms for boundary effects.
      let last = Math.min(frames, limit + block) - 1;
      while (last > attack && Math.abs(sample(last, ch)) <= 50) last--;
      assert.ok(Math.abs(last - limit) <= block + 1, 'release ' + last);
      function window(from) {
        let crossings = 0;
        let peak = 0;
        for (let i = from; i < from + frame(0.08); i++) {
          const value = sample(i, ch);
          if (value > 0 && sample(i - 1, ch) <= 0) crossings++;
          peak = Math.max(peak, Math.abs(value));
          const right = sample(i, 1);
          assert.ok(
            Math.abs(sample(i, 0) - (pitch === 880 ? -right : right)) <= 1,
            'stereo at ' + i,
          );
        }
        assert.ok(Math.abs(crossings - pitch * 0.08) <= 1, 'crossings ' + crossings);
        // The automation has returned to zero dB by the first pulse.
        if (pitch === 550) assert.ok(Math.abs(peak - 0.08 * 32768) <= 2, 'pulse peak ' + peak);
        else if (pitch === 880) assert.ok(Math.abs(peak - 4096) <= 2, 'recording peak ' + peak);
        else assert.ok(peak > 1000, 'peak ' + peak);
        return { crossings, peak };
      }
      const { crossings, peak } = window(first + frame(0.01));
      window(limit - frame(0.09));
      return { attack, crossings, peak };
    });
    observations.push(channels);
    cursor = limit + block;
  }
  return observations;
}

// The Track starts on the nearest 64-frame boundary. 0.5 s is exactly
// 22,050 samples but its scheduled duration rounds up to 345 blocks.
function compareTail(stage, electron, rust) {
  const cutoff = Math.round(frame(3) / block) * block + frame(0.5);
  assert.equal(cutoff, 154338);
  assert.ok(electron.equals(rust), stage + ' full stereo PCM');
  // Check against the source too, so matching early cuts cannot pass.
  // The trim falls exactly 440 cycles into the 880 Hz recording.
  // Allow two PCM units for quantization and 48 to 44.1 kHz interpolation.
  for (let i = cutoff - block; i < cutoff; i++) {
    const tone = 4096 * Math.sin((2 * Math.PI * 880 * (i - cutoff)) / rate);
    assert.ok(Math.abs(rust.readInt16LE(i * 4) - tone) <= 2, stage + ' left at ' + i);
    assert.ok(Math.abs(rust.readInt16LE(i * 4 + 2) + tone) <= 2, stage + ' right at ' + i);
  }
  assert.ok(!rust.subarray(cutoff * 4).some(Boolean), stage + ' silent trim padding');
}

export async function compareAudio(recording, pairs, measurements) {
  const log = measurements ? console.error : console.log;
  const engine = process.env.BLUE_ENGINE_PATH;
  assert.ok(engine && isAbsolute(engine), 'Set BLUE_ENGINE_PATH');
  assert.equal(sha(recording), approved.recording);
  for (const stage of ['original', 'edited'])
    assert.deepEqual(
      pairs[stage].map(sha),
      approved[stage],
      stage + ' disk CSD changed. Review before execution.',
    );
  const dir = mkdtempSync(join(tmpdir(), 'blue-audio-'));
  try {
    mkdirSync(join(dir, 'media'));
    writeFileSync(join(dir, 'empty.rc'), '');
    writeFileSync(join(dir, 'media', 'source.wav'), recording);
    const env = {
      ...process.env,
      HOME: dir,
      USERPROFILE: dir,
      TMPDIR: dir,
      TMP: dir,
      TEMP: dir,
      CSOUND7RC: join(dir, 'empty.rc'),
      CSOUNDRC: join(dir, 'empty.rc'),
      BLUE_VERIFY_USER_DATA_PATH: join(dir, 'profile'),
      BLUE_LIBRARY_LEGACY: join(dir, 'legacy'),
    };
    delete env.BLUE_ENGINE_METER_REQUEST;
    delete env.BLUE_ENGINE_REPORT_PROGRESS;
    const observations = {};
    const expected = {};
    for (const stage of ['original', 'edited']) {
      const [electron, rust] = pairs[stage].map((csd, i) =>
        renderPcm(engine, dir, stage + '-' + i, csd, rate, env),
      );
      expected[stage] = [sha(electron), sha(rust)];
      observations[stage] = measure(electron, stage === 'edited');
      assert.deepEqual(measure(rust, stage === 'edited'), observations[stage]);
      compareTail(stage, electron, rust);
      log(
        stage,
        electron.length / 4,
        'stereo frames',
        sha(electron),
        sha(rust),
        observations[stage],
      );
    }
    const gain = observations.edited[1][0].peak / observations.original[1][0].peak;
    assert.ok(gain > 1.3 && gain < 1.42, 'Master volume ratio ' + gain);
    if (measurements) {
      await measureOffline({
        engine,
        dir,
        env,
        expected,
        approved,
        projects: measurements,
        rate,
        sha,
      });
    }
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}
