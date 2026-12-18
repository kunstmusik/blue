import { realpathSync, writeFileSync } from 'node:fs';
import { join, toNamespacedPath } from 'node:path';

// Two seconds of stereo PCM16 silence. The reference embeds the source path
// directly, so give every compiler the same resolved file in this fixture.
export function audioCase(directory, exampleXml) {
  const channels = 2;
  const sampleRate = 8000;
  const frames = 2 * sampleRate;
  const block = channels * 2;
  const wav = Buffer.alloc(44 + frames * block);
  wav.write('RIFF', 0);
  wav.writeUInt32LE(wav.length - 8, 4);
  wav.write('WAVEfmt ', 8);
  wav.writeUInt32LE(16, 16);
  wav.writeUInt16LE(1, 20);
  wav.writeUInt16LE(channels, 22);
  wav.writeUInt32LE(sampleRate, 24);
  wav.writeUInt32LE(sampleRate * block, 28);
  wav.writeUInt16LE(block, 32);
  wav.writeUInt16LE(16, 34);
  wav.write('data', 36);
  wav.writeUInt32LE(frames * block, 40);
  const file = join(directory, 'host audio.wav');
  writeFileSync(file, wav);
  const path = toNamespacedPath(realpathSync.native(file));
  const escaped = path.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');
  const xml = exampleXml
    .replace('blue.soundObject.GenericScore', 'blue.soundObject.AudioFile')
    .replace(
      '<score>i1 0 2 440 0.2</score>',
      () =>
        `<soundFileName>${escaped}</soundFileName><csoundPostCode>outs aChannel1, aChannel2</csoundPostCode>`,
    )
    .replace('</blueData>', '<renderStartTime>0.5</renderStartTime></blueData>');
  const request = { kind: 'audio', path };
  return { xml, request, reply: { ...request, channels, sampleRate, frames } };
}
