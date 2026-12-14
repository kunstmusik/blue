// SPDX-License-Identifier: GPL-3.0-or-later
import { isDeepStrictEqual } from 'node:util';
import { createHash } from 'node:crypto';
import { readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const headerBytes = 48;
const rowBytes = 56;
const frameBytes = 8; // stereo float32
const nativeFrameBytes = 16;
const anchorFrames = 128;
const anchorSearchFrames = 16384;
const rawName = 'coreaudio.trace';

class DevicePcmMismatch extends Error {}

function assert(condition, message) {
  if (!condition) throw new Error(message);
}

function readTrace(bytes) {
  assert(
    bytes.length >= headerBytes && bytes.subarray(0, 8).toString() === 'BLUEAU01',
    'Invalid AUHAL capture header.',
  );
  const [device, rate, buffer, safety, latency, count, frames, overloads, dropped, complete] =
    Array.from({ length: 10 }, (_, i) => bytes.readUInt32LE(8 + 4 * i));
  assert(
    device > 0 && (rate === 44100 || rate === 48000) && buffer > 0,
    'Invalid AUHAL device or sample format.',
  );
  assert(complete === 1 && dropped === 0 && count > 1, 'AUHAL capture dropped observations.');
  const sampleStart = headerBytes + rowBytes * count + 8 * overloads;
  assert(bytes.length === sampleStart + frames * frameBytes, 'AUHAL capture lengths disagree.');
  let expectedOffset = 0;
  const rows = Array.from({ length: count }, (_, i) => {
    const at = headerBytes + rowBytes * i;
    const [frame, host, enter, stockExit, exit] = Array.from({ length: 5 }, (_, field) =>
      bytes.readBigUInt64LE(at + field * 8),
    );
    const size = bytes.readUInt32LE(at + 40);
    const offset = bytes.readUInt32LE(at + 44);
    const status = bytes.readInt32LE(at + 48);
    const flags = bytes.readUInt32LE(at + 52);
    assert(size === buffer && offset === expectedOffset, 'AUHAL callback period changed.');
    assert(enter > 0n && enter < stockExit && stockExit <= exit, 'Invalid AUHAL callback times.');
    expectedOffset += size;
    return { frame, host, enter, stockExit, exit, size, offset, status, flags };
  });
  assert(expectedOffset === frames, 'AUHAL PCM length differs from render callback coverage.');
  const xrunTimes = Array.from({ length: overloads }, (_, i) =>
    bytes.readBigUInt64LE(headerBytes + rowBytes * count + i * 8),
  );
  assert(
    xrunTimes.every((time) => time > 0n),
    'Unfinished AUHAL overload notification.',
  );
  return {
    device,
    rate,
    buffer,
    safety,
    latency,
    rows,
    xrunTimes,
    pcm: Buffer.from(bytes.subarray(sampleStart)),
  };
}

function nativeFloat32(master, rate) {
  assert(
    master.length > 16 &&
      master.subarray(0, 8).toString() === 'BLUEMAST' &&
      master.readUInt32LE(8) === rate &&
      master.readUInt32LE(12) === 2 &&
      (master.length - 16) % (64 * nativeFrameBytes) === 0,
    'Invalid 64-frame stereo BLUEMAST capture.',
  );
  const pcm = Buffer.alloc((master.length - 16) / 2);
  for (let i = 0; i < pcm.length; i += 4) {
    const sample = master.readDoubleLE(16 + i * 2);
    assert(
      Number.isFinite(sample) && Math.abs(sample) <= 1,
      'Native PCM exceeds float output range.',
    );
    pcm.writeFloatLE(sample, i);
  }
  return pcm;
}

function normalizeZero(pcm) {
  for (let i = 0; i < pcm.length; i += 4) {
    if (pcm.readUInt32LE(i) === 0x80000000) pcm.writeUInt32LE(0, i);
  }
}

function findAnchor(native, device, first, last) {
  const step = first <= last ? anchorFrames : -anchorFrames;
  for (let frame = first; step > 0 ? frame <= last : frame >= last; frame += step) {
    const at = frame * frameBytes;
    const window = native.subarray(at, at + anchorFrames * frameBytes);
    if (!window.some(Boolean)) continue;
    const match = device.indexOf(window);
    if (match === -1 || match % frameBytes || device.indexOf(window, match + 1) !== -1) continue;
    const sha = createHash('sha256').update(window).digest('hex');
    return { native: frame, device: match / frameBytes, bytes: sha };
  }
  throw new Error('No unique non-silent PCM anchor in a boundary window.');
}

function verifyDevicePcm(native, aligned, master, coveringCallbacks, start, buffer) {
  if (aligned.equals(native)) return null;
  const frames = native.length / frameBytes;
  let sample = 0;
  while (aligned.readUInt32LE(sample) === native.readUInt32LE(sample)) sample += 4;
  const difference = Math.floor(sample / frameBytes);
  const close = coveringCallbacks.findLast((row) => row.offset <= start + difference);
  const first = close.offset - start;
  const length = frames - first;
  // Stock AuHAL closes by ramping the queued block from unity to zero.
  // Check the complete calculated curve against both physical channels,
  // and accept it only in the final two callback periods.
  if (first >= 0 && length > 1 && length <= 2 * buffer) {
    let exact = true;
    for (let frame = first; frame < frames && exact; frame++) {
      const gain = (frames - frame - 1) / (length - 1);
      for (let channel = 0; channel < 2; channel++) {
        const before = master.readDoubleLE(16 + frame * nativeFrameBytes + channel * 8);
        const observed = aligned.readFloatLE(frame * frameBytes + channel * 4);
        if (Math.fround(before * gain) !== observed) exact = false;
      }
    }
    if (exact) return { startFrame: first, endFrame: frames };
  }
  throw new DevicePcmMismatch(
    `AUHAL output differs from the expected float32 PCM at native frame ${difference}.`,
  );
}

// A shifted anchor is always a failed trial. Locate whole silent insertions
// only when deleting those callbacks explains *every* other sample.
function locateSilentInsertions(rows, pcm, native, master, start, shift, buffer, rate, safety) {
  if (shift <= 0 || shift % buffer || start < 0 || start % buffer) return [];
  const frames = native.length / frameBytes;
  const end = start + frames + shift;
  if (end * frameBytes > pcm.length) return [];
  const aligned = Buffer.alloc(native.length);
  const gaps = [];
  const kept = [];
  let frame = 0;
  for (const row of rows) {
    if (row.offset < start || row.offset >= end) continue;
    const block = pcm.subarray(row.offset * frameBytes, (row.offset + buffer) * frameBytes);
    const expected = native.subarray(frame * frameBytes, (frame + buffer) * frameBytes);
    if (expected.length === block.length && !block.some(Boolean) && expected.some(Boolean)) {
      gaps.push({
        nativeFrame: frame,
        deviceFrame: String(row.frame),
        callbackStartNs: String(row.enter),
        stockDurationNs: Number(row.stockExit - row.enter),
        metDeadline: row.exit <= row.host - BigInt(Math.ceil((safety * 1e9) / rate)),
      });
      if (gaps.length * buffer > shift) return [];
      continue;
    }
    if (frame >= frames) return [];
    kept.push({ ...row, offset: frame });
    block.copy(aligned, frame * frameBytes);
    frame += buffer;
  }
  if (frame < frames || gaps.length * buffer !== shift) return [];
  try {
    verifyDevicePcm(native, aligned, master, kept, 0, buffer);
  } catch (error) {
    if (error instanceof DevicePcmMismatch) return [];
    throw error;
  }
  return gaps;
}

export function convertCoreAudioTrace(raw, master, expectedBuffer) {
  const { rows, xrunTimes, pcm, rate, device, buffer, safety, latency } = readTrace(raw);
  assert(expectedBuffer === undefined || expectedBuffer === buffer, 'Wrong AUHAL buffer size.');
  const native = nativeFloat32(master, rate);
  normalizeZero(native);
  normalizeZero(pcm);
  const frames = native.length / frameBytes;
  // A parked mixer can already be performing before Play produces its first sample.
  // Start the search there and still verify callback timing and PCM back to frame zero.
  let firstSound = 0;
  while (firstSound < frames && native.readBigUInt64LE(firstSound * frameBytes) === 0n)
    firstSound++;
  const firstWindow = Math.floor(firstSound / anchorFrames) * anchorFrames;
  // Extra render time can also leave seconds of silence after the last release.
  // Bound both anchor searches by the signal, but compare the entire capture below.
  let soundEnd = frames;
  while (soundEnd > firstSound && native.readBigUInt64LE((soundEnd - 1) * frameBytes) === 0n)
    soundEnd--;
  const span = Math.min(anchorSearchFrames, Math.floor((soundEnd - firstWindow) / 2));
  assert(span >= anchorFrames, 'Native capture is too short for two independent anchors.');
  const first = findAnchor(native, pcm, firstWindow, firstWindow + span - anchorFrames);
  const last = findAnchor(native, pcm, soundEnd - anchorFrames, soundEnd - span);
  const start = first.device - first.native;
  const end = start + frames;
  const offsetChange = last.device - last.native - start;
  if (offsetChange !== 0) {
    const gaps = locateSilentInsertions(
      rows,
      pcm,
      native,
      master,
      start,
      offsetChange,
      buffer,
      rate,
      safety,
    );
    const error = new DevicePcmMismatch(
      `The independently matched AUHAL PCM anchors shifted by ${offsetChange} frames during playback.`,
    );
    if (gaps.length) error.silentCallbacks = gaps;
    throw error;
  }
  assert(
    start >= 0 && end * frameBytes <= pcm.length,
    'AUHAL PCM does not cover the native capture.',
  );
  const aligned = pcm.subarray(start * frameBytes, end * frameBytes);
  const covered = rows.filter((row) => row.offset < end && row.offset + row.size > start);
  assert(covered.length > 1, 'Missing AUHAL callbacks in the aligned window.');
  const closeFade = verifyDevicePcm(native, aligned, master, covered, start, buffer);
  const nsFor = (n) => BigInt(Math.ceil((n * 1e9) / rate));
  const period = nsFor(buffer);
  const safetyNs = nsFor(safety);
  const begin = (row) => row.host - safetyNs - period;
  assert(begin(covered[0]) > 0n, 'AUHAL timestamps cannot resolve to host clock cycles.');
  // AUHAL's render timestamp is the device output sample time. The hardware
  // safety offset is the lead time reserved for IO ahead of that sample.
  // Refuse a clock which starts callbacks substantially before the implied
  // cycle: it does not establish that these fields share this mapping.
  assert(
    covered.every((row) => row.enter + nsFor(64) >= begin(row)),
    'AUHAL callback clock is inconsistent with the output period and hardware safety offset.',
  );
  const callbacks = covered.map((row, i) => {
    const cycle = begin(row);
    const nextCycle = i + 1 < covered.length ? begin(covered[i + 1]) : cycle + period;
    return {
      deviceFrame: row.frame.toString(),
      frames: row.size,
      deviceTimestampNs: cycle.toString(),
      callbackStartNs: row.enter.toString(),
      callbackEndNs: row.exit.toString(),
      deadlineNs: (row.host - safetyNs).toString(),
      xruns:
        xrunTimes.filter((time) => time >= cycle && time < nextCycle).length +
        Number(row.status !== 0 || Boolean(row.flags & (1 << 8))), // PostRenderError
      discontinuities: 0,
    };
  });
  function locate(offset) {
    const row = rows.find((entry) => offset >= entry.offset && offset < entry.offset + entry.size);
    assert(row, 'No observed callback for a PCM anchor.');
    return row.frame + BigInt(offset - row.offset);
  }
  const origin = locate(first.device) - BigInt(first.native);
  const ending = locate(last.device) + BigInt(frames - last.native);
  assert(
    origin >= 0n && ending - origin === BigInt(frames),
    'Device sample-time anchors disagree.',
  );
  const evidence = (anchor) => {
    const label = locate(anchor.device);
    return `${rawName} float32 window native frame ${anchor.native}, device frame ${label}, SHA-256 ${anchor.bytes}`;
  };
  const trace = {
    rawTrace: rawName,
    complete: true,
    droppedEvents: 0,
    anchors: [
      { nativeFrame: '0', deviceFrame: origin.toString(), evidence: evidence(first) },
      { nativeFrame: String(frames), deviceFrame: ending.toString(), evidence: evidence(last) },
    ],
    callbacks,
  };
  return {
    trace,
    capture: {
      device,
      sampleRate: rate,
      bufferFrames: buffer,
      safetyFrames: safety,
      latencyFrames: latency,
      matchedFrames: frames,
      callbackCount: callbacks.length,
      closeFade,
      maximumStockCallbackNs: Math.max(...covered.map((row) => Number(row.stockExit - row.enter))),
      maximumObserverNs: Math.max(...covered.map((row) => Number(row.exit - row.stockExit))),
      rawSha256: createHash('sha256').update(raw).digest('hex'),
    },
  };
}

const invoked = process.argv[1] && pathToFileURL(resolve(process.argv[1])).href === import.meta.url;
if (invoked) {
  try {
    const [trial, mode, buffer, ...extra] = process.argv.slice(2);
    if (
      !trial ||
      (mode && mode !== '--verify') ||
      (buffer !== undefined && !/^[1-9]\d*$/.test(buffer)) ||
      extra.length
    )
      throw new Error(
        'Usage: node scripts/performance/convert-coreaudio-fixture.mjs TRIAL [--verify [BUFFER]]',
      );
    const raw = readFileSync(join(trial, rawName));
    const master = readFileSync(join(trial, 'master.bluemast'));
    const { trace, capture } = convertCoreAudioTrace(raw, master, buffer && Number(buffer));
    const driverPath = join(trial, 'driver.json');
    if (mode === '--verify') {
      assert(
        isDeepStrictEqual(JSON.parse(readFileSync(driverPath, 'utf8')), trace),
        'driver.json differs from the raw AUHAL capture.',
      );
    } else {
      writeFileSync(driverPath, JSON.stringify(trace, null, 2) + '\n', { flag: 'wx' });
    }
    console.log(JSON.stringify(capture, null, 2));
  } catch (error) {
    console.error(error instanceof Error ? error.message : String(error));
    if (error instanceof DevicePcmMismatch && error.silentCallbacks)
      console.error(JSON.stringify({ silentCallbacks: error.silentCallbacks }));
    process.exitCode = error instanceof DevicePcmMismatch ? 2 : 1;
  }
}
