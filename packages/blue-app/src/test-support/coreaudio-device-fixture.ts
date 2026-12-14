import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { coreAudioTraceName } from './device-performance-evidence';

/** Deterministic stereo PCM and AUHAL callback rows. This fixture opens no audio device. */
export function writeCoreAudioFixture(
  directory: string,
  rate: number,
  callbackFrames: number,
  frames: number,
) {
  const driverFrames = frames + 2 * callbackFrames;
  const rows = driverFrames / callbackFrames;
  const rowBytes = 56;
  const headerBytes = 48;
  const pcmStart = headerBytes + rows * rowBytes;
  const master = Buffer.alloc(16 + frames * 16);
  master.write('BLUEMAST');
  master.writeUInt32LE(rate, 8);
  master.writeUInt32LE(2, 12);
  const raw = Buffer.alloc(pcmStart + driverFrames * 8);
  raw.write('BLUEAU01');
  for (const [index, value] of [
    109,
    rate,
    callbackFrames,
    0,
    0,
    rows,
    driverFrames,
    0,
    0,
    1,
  ].entries()) {
    raw.writeUInt32LE(value, 8 + index * 4);
  }
  const period = BigInt(Math.ceil((callbackFrames * 1e9) / rate));
  for (let row = 0; row < rows; row++) {
    const at = headerBytes + row * rowBytes;
    const cycle = 1_000_000_000n + BigInt(row) * period;
    const frame = row * callbackFrames;
    raw.writeBigUInt64LE(BigInt(frame), at);
    raw.writeBigUInt64LE(cycle + period, at + 8);
    raw.writeBigUInt64LE(cycle + 10_000n, at + 16);
    raw.writeBigUInt64LE(cycle + 20_000n, at + 24);
    raw.writeBigUInt64LE(cycle + 21_000n, at + 32);
    raw.writeUInt32LE(callbackFrames, at + 40);
    raw.writeUInt32LE(frame, at + 44);
  }
  const alignedPcmStart = pcmStart + callbackFrames * 8;
  for (let sample = 0; sample < frames * 2; sample++) {
    const value = Math.sin(sample / 44) / 3 + Math.cos(sample / 19) / 4;
    master.writeDoubleLE(value, 16 + sample * 8);
    raw.writeFloatLE(value, alignedPcmStart + sample * 4);
  }
  const rawPath = join(directory, coreAudioTraceName);
  writeFileSync(join(directory, 'master.bluemast'), master);
  writeFileSync(rawPath, raw);
  function insertSilentCallback() {
    const damaged = Buffer.from(raw);
    const periodBytes = callbackFrames * 8;
    const inserted = alignedPcmStart + periodBytes;
    raw.copy(damaged, inserted + periodBytes, inserted, raw.length - periodBytes);
    damaged.fill(0, inserted, inserted + periodBytes);
    writeFileSync(rawPath, damaged);
  }
  return { raw, insertSilentCallback };
}
