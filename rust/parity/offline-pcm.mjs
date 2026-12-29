import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

// Compare PCM without container metadata such as creation dates.
export function pcm(wav, rate) {
  assert.equal(wav.toString('ascii', 0, 4), 'RIFF');
  assert.equal(wav.toString('ascii', 8, 12), 'WAVE');
  let stereo16 = false;
  for (let i = 12; i + 8 <= wav.length;) {
    const id = wav.toString('ascii', i, i + 4);
    const size = wav.readUInt32LE(i + 4);
    i += 8;
    assert.ok(size <= wav.length - i);
    if (id === 'fmt ') {
      assert.ok(size >= 16);
      if (rate !== undefined) assert.equal(wav.readUInt32LE(i + 4), rate);
      stereo16 =
        wav.readUInt16LE(i) === 1 &&
        wav.readUInt16LE(i + 2) === 2 &&
        wav.readUInt16LE(i + 14) === 16;
    }
    if (id === 'data') {
      assert.ok(stereo16 && size > 0 && size % 4 === 0);
      return wav.subarray(i, i + size);
    }
    i += size + (size % 2);
  }
  assert.fail('Missing PCM data');
}

export function renderPcm(engine, dir, file, csd, rate, env = process.env) {
  const input = join(dir, file + '.csd');
  const output = join(dir, file + '.wav');
  writeFileSync(input, csd);
  execFileSync(engine, ['--run-csound', '--', '-W', '-s', '-o', output, input], {
    cwd: dir,
    env,
    stdio: 'pipe',
    timeout: 30_000,
  });
  return pcm(readFileSync(output), rate);
}
