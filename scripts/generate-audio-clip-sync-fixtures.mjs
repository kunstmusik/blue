// SPDX-License-Identifier: GPL-3.0-or-later
import { createHash } from 'node:crypto';
import { mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const tone = (hz, seconds) => Math.sin(2 * Math.PI * hz * seconds);

export function generateAudioClipSyncFixtures(directory) {
  const fixtures = [];
  function write(name, sampleRate, duration, channels, sample) {
    const frames = Math.round(sampleRate * duration);
    const data = Buffer.alloc(44 + frames * channels * 2);
    data.write('RIFF', 0);
    data.writeUInt32LE(data.length - 8, 4);
    data.write('WAVEfmt ', 8);
    data.writeUInt32LE(16, 16);
    data.writeUInt16LE(1, 20);
    data.writeUInt16LE(channels, 22);
    data.writeUInt32LE(sampleRate, 24);
    data.writeUInt32LE(sampleRate * channels * 2, 28);
    data.writeUInt16LE(channels * 2, 32);
    data.writeUInt16LE(16, 34);
    data.write('data', 36);
    data.writeUInt32LE(data.length - 44, 40);
    for (let frame = 0; frame < frames; frame++) {
      for (let channel = 0; channel < channels; channel++) {
        const value = sample(frame / sampleRate, channel);
        data.writeInt16LE(Math.round(32767 * value), 44 + 2 * (frame * channels + channel));
      }
    }
    const fileName = name + '-' + sampleRate + '.wav';
    writeFileSync(join(directory, fileName), data);
    fixtures.push({
      fileName,
      sampleRate,
      channels,
      frames,
      sha256: createHash('sha256').update(data).digest('hex'),
    });
  }

  for (const rate of [44100, 48000]) {
    write('four-beat-phrase', rate, 2, 1, (t) => {
      const phase = t % 0.5;
      return 0.4 * tone(440, t) * Math.max(0, Math.min(1, phase / 0.01, (0.4 - phase) / 0.01));
    });
    write('continuous-tone', rate, 2, 1, (t) => 0.35 * tone(440, t));
    write('two-tone', rate, 2, 1, (t) => 0.35 * tone(t < 1 ? 240 : 720, t));
    write('drum-attacks', rate, 2, 1, (t) => {
      const phase = t % 0.5;
      return Math.exp(-phase * 70) * (0.45 * tone(130, phase) + 0.25 * tone(2113, phase));
    });
    write('correlated-stereo', rate, 2, 2, (t) => 0.35 * tone(440, t));
    write('opposite-stereo', rate, 2, 2, (t, ch) => (ch ? -0.35 : 0.35) * tone(440, t));
    write('offset-stereo', rate, 10, 2, (t, ch) => {
      const frequency = t < 6 ? [220, 330] : t < 7 ? [440, 660] : t < 8 ? [550, 770] : [990, 1100];
      return (ch ? 0.2 : 0.4) * tone(frequency[ch], t);
    });
  }
  return fixtures;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const directory = mkdtempSync(join(tmpdir(), 'blue-audioclip-sync-'));
  const fixtures = generateAudioClipSyncFixtures(directory);
  process.stdout.write(JSON.stringify({ directory, fixtures }, null, 2) + '\n');
}
