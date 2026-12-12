// SPDX-License-Identifier: GPL-3.0-or-later
import { expect, it } from 'vite-plus/test';
import { convertCoreAudioTrace } from './convert-coreaudio-fixture.mjs';

function fixture(silentPrefix = 0) {
  const frames = 768 + silentPrefix;
  const origin = 512;
  const deviceFrames = 1536 + silentPrefix;
  const measured = 512;
  const devicePeriodNs = 10666667n;
  const safetyNs = 1541667n;
  const rows = deviceFrames / measured;
  const headerBytes = 48;
  const rowBytes = 56;
  const pcmOffset = headerBytes + rows * rowBytes + 8;
  const raw = Buffer.alloc(pcmOffset + deviceFrames * 8);
  raw.write('BLUEAU01');
  for (const [i, value] of [109, 48000, measured, 74, 70, rows, deviceFrames, 1, 0, 1].entries())
    raw.writeUInt32LE(value, 8 + i * 4);
  for (let i = 0; i < rows; i++) {
    const at = headerBytes + i * rowBytes;
    const cycle = 2000000000n + BigInt(i) * devicePeriodNs;
    for (const [field, value] of [
      BigInt(i * measured),
      cycle + devicePeriodNs + safetyNs,
      cycle + 30000n,
      cycle + 38000n,
      cycle + 39500n,
    ].entries())
      raw.writeBigUInt64LE(value, at + field * 8);
    raw.writeUInt32LE(measured, at + 40);
    raw.writeUInt32LE(i * measured, at + 44);
  }
  raw.writeBigUInt64LE(2000100000n + devicePeriodNs, pcmOffset - 8);
  const master = Buffer.alloc(16 + frames * 16);
  master.write('BLUEMAST');
  master.writeUInt32LE(48000, 8);
  master.writeUInt32LE(2, 12);
  for (let i = silentPrefix * 2; i < frames * 2; i++) {
    const sample = i === 0 ? -0 : Math.cos(i / 399) * 0.17 + Math.sin(i / 31) * 0.31;
    master.writeDoubleLE(sample, 16 + i * 8);
    raw.writeFloatLE(sample || 0, pcmOffset + origin * 8 + i * 4);
  }
  return { raw, master, pcmOffset, origin };
}

it('covers the initial silent callbacks of a parked mixer before the audible anchors', () => {
  const parked = 32768;
  const { raw, master, pcmOffset, origin } = fixture(parked);
  const { trace, capture } = convertCoreAudioTrace(raw, master);
  expect(trace.anchors[0]).toMatchObject({ nativeFrame: '0', deviceFrame: String(origin) });
  expect(trace.anchors[0].evidence).toContain(`native frame ${parked},`);
  expect(trace.callbacks[0].deviceFrame).toBe(String(origin));
  expect(capture.matchedFrames).toBe(parked + 768);
  raw.writeFloatLE(0.125, pcmOffset + (origin + 690) * 8);
  expect(() => convertCoreAudioTrace(raw, master)).toThrow('native frame 690');
});

it('aligns all rendered PCM from two independent windows and reports an observed HAL overload', () => {
  const { raw, master } = fixture();
  const { trace, capture } = convertCoreAudioTrace(raw, master);
  expect(trace.anchors.map(({ nativeFrame, deviceFrame }) => [nativeFrame, deviceFrame])).toEqual([
    ['0', '512'],
    ['768', '1280'],
  ]);
  expect(trace.anchors[0].evidence).not.toEqual(trace.anchors[1].evidence);
  expect(trace.callbacks).toMatchObject([
    {
      frames: 512,
      deviceTimestampNs: '2010666667',
      deadlineNs: '2021333334',
      xruns: 1,
    },
    { frames: 512, deadlineNs: '2032000001', xruns: 0 },
  ]);
  expect(capture).toMatchObject({
    matchedFrames: 768,
    callbackCount: 2,
    maximumStockCallbackNs: 8000,
    maximumObserverNs: 1500,
  });
});

it('refuses a dropped callback, wrong format, wrong clock, or a PCM mismatch between the anchors', () => {
  const { raw, master, pcmOffset, origin } = fixture();
  for (const [mutate, failure] of [
    [(copy) => copy.writeUInt32LE(1, 40), 'dropped observations'],
    [(copy) => copy.writeUInt32LE(44100, 12), 'sample format'],
    [(copy) => copy.writeBigUInt64LE(2500000000n, 48 + 56 + 8), 'callback clock'],
    [(copy) => copy.writeFloatLE(0.125, pcmOffset + (origin + 352) * 8), 'native frame 352'],
    [(copy) => copy.writeBigUInt64LE(513n, 48 + 56), 'sample-time anchors disagree'],
  ]) {
    const changed = Buffer.from(raw);
    mutate(changed);
    expect(() => convertCoreAudioTrace(changed, master)).toThrow(failure);
  }
});

it('compares the exact stock close ramp and catches a one-sample error inside it', () => {
  const { raw, master, pcmOffset, origin } = fixture();
  for (let frame = 512; frame < 768; frame++) {
    const gain = (767 - frame) / 255;
    for (let channel = 0; channel < 2; channel++)
      raw.writeFloatLE(
        master.readDoubleLE(16 + frame * 16 + channel * 8) * gain,
        pcmOffset + (origin + frame) * 8 + channel * 4,
      );
  }
  const { capture, trace } = convertCoreAudioTrace(raw, master);
  expect(capture.closeFade).toEqual({ startFrame: 512, endFrame: 768 });
  expect(trace.anchors[1].deviceFrame).toBe('1280');
  expect(trace.callbacks).toHaveLength(2);
  raw.writeFloatLE(0.125, pcmOffset + (origin + 677) * 8);
  expect(() => convertCoreAudioTrace(raw, master)).toThrow('expected float32 PCM');
});

it('reports an inserted silent period despite continuous callback timestamps and counters', () => {
  const { raw, master, pcmOffset, origin } = fixture();
  const insert = pcmOffset + (origin + 320) * 8;
  const after = insert + 64 * 8;
  raw.copy(raw, after, insert, raw.length - (after - insert));
  raw.fill(0, insert, after);
  expect(() => convertCoreAudioTrace(raw, master)).toThrow('anchors shifted by 64 frames');
});
