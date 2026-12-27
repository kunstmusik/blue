// Opt-in comparison using controlled media and offline output only.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { isAbsolute, join } from 'node:path';
import { referenceRequire } from './reference-build.mjs';

const { BLUE_ENGINE_PATH: engine, BLUE_HOST_BINARY: host } = process.env;
assert.ok(engine && isAbsolute(engine), 'Set BLUE_ENGINE_PATH to the absolute Blue Engine path.');
assert.ok(host && isAbsolute(host), 'Set BLUE_HOST_BINARY to the absolute blue-host path.');

const { readProjectXml, createAudioLayoutManifest } = referenceRequire('index.js');
const rate = 48_000;
const fixture = readFileSync(
  new URL('../fixtures/scheduled-track-excerpt.blue', import.meta.url),
  'utf8',
);
const directory = mkdtempSync(join(tmpdir(), 'blue-track-tempo-pcm-'));
const source = join(directory, 'source.wav');

function wave(stereo = false) {
  const data = Buffer.alloc(44 + rate * 4);
  data.write('RIFF', 0);
  data.writeUInt32LE(data.length - 8, 4);
  data.write('WAVEfmt ', 8);
  data.writeUInt32LE(16, 16);
  data.writeUInt16LE(1, 20);
  data.writeUInt16LE(2, 22);
  data.writeUInt32LE(rate, 24);
  data.writeUInt32LE(rate * 4, 28);
  data.writeUInt16LE(4, 32);
  data.writeUInt16LE(16, 34);
  data.write('data', 36);
  data.writeUInt32LE(rate * 4, 40);
  for (let i = 0; i < rate; i++) {
    const tone = (hz) => Math.round(3500 * Math.sin((2 * Math.PI * hz * i) / rate));
    // A misplaced half-second selection must include a different pitch.
    const offset = i < rate / 4 ? 440 : i >= (3 * rate) / 4 ? 880 : 0;
    const left = stereo ? tone(440 + offset) : tone(439);
    data.writeInt16LE(left, 44 + i * 4);
    data.writeInt16LE(stereo ? tone(660 + offset) : -left, 46 + i * 4);
  }
  return data;
}

function pcm(wav) {
  assert.equal(wav.toString('ascii', 0, 4), 'RIFF');
  assert.equal(wav.toString('ascii', 8, 12), 'WAVE');
  let format;
  let signal;
  for (let i = 12; i + 8 <= wav.length;) {
    const id = wav.toString('ascii', i, i + 4);
    const size = wav.readUInt32LE(i + 4);
    const start = i + 8;
    assert.ok(start + size <= wav.length);
    if (id === 'fmt ') format = wav.subarray(start, start + size);
    if (id === 'data') signal = wav.subarray(start, start + size);
    i = start + size + (size % 2);
  }
  assert.ok(format && format.length >= 16 && signal);
  assert.equal(format.readUInt16LE(0), 1);
  assert.equal(format.readUInt16LE(2), 2);
  assert.equal(format.readUInt32LE(4), rate);
  assert.equal(format.readUInt16LE(14), 16);
  assert.equal(signal.length % 4, 0);
  return signal;
}

function render(name, csd) {
  const input = join(directory, name + '.csd');
  const output = join(directory, name + '.wav');
  writeFileSync(input, csd);
  execFileSync(engine, ['--run-csound', '--', '-W', '-s', '-o', output, input], {
    cwd: directory,
    stdio: 'pipe',
    timeout: 20_000,
  });
  return pcm(readFileSync(output));
}

function rms(signal, from, through) {
  const start = Math.round(from * rate) * 4;
  const end = Math.round(through * rate) * 4;
  assert.ok(end <= signal.length, 'PCM ends before the observation window');
  let power = 0;
  for (let i = start; i < end; i += 2) power += signal.readInt16LE(i) ** 2;
  return Math.sqrt(power / ((end - start) / 2));
}

function compile(name, xml, layout, rejected = false) {
  const project = join(directory, name + '.blue');
  writeFileSync(project, xml);
  const parsed = readProjectXml(xml);
  assert.ok(parsed.ok, JSON.stringify(parsed.diagnostics));
  const electron = () => parsed.value.toDiskCSD(undefined, layout);
  const rust = () =>
    execFileSync(host, ['--audio-root', directory, '--disk', project], {
      encoding: 'utf8',
      timeout: 20_000,
      stdio: ['ignore', 'pipe', 'pipe'],
    });
  if (rejected) {
    assert.throws(electron, { code: 'UNSUPPORTED_AUDIO_CLIP_TEMPO' }, name);
    assert.throws(rust, { status: 1, stdout: '', stderr: /constant project tempo/ }, name);
    return;
  }
  return { reference: electron(), native: rust() };
}

// The readers use different attack and interpolation algorithms. Compare
// timing and sustained pitch independently against the authored passage.
function observe(name, signal, onset, ratio) {
  const start = onset * rate;
  const end = start + rate;
  const channels = [440, 660].map((pitch, ch) => {
    const sample = (i) => signal.readInt16LE(i * 4 + ch * 2);
    let first;
    let last;
    let crossings = 0;
    for (let i = 0; i < signal.length / 4; i++) {
      const value = sample(i);
      if (Math.abs(value) > 100) {
        first ??= i;
        last = i;
      }
      if (i >= start + rate / 4 && i < end - rate / 4 && value >= 0 && sample(i - 1) < 0)
        crossings++;
    }
    const hz = crossings * 2;
    const label = name + ' channel ' + ch;
    // Allow one control period outside the note and one 1024-frame
    // analysis window for the attack and release inside the note.
    assert.ok(first >= start - 64 && first <= start + 1024, label + ' onset ' + first);
    assert.ok(last >= end - 1024 && last < end + 64, label + ' tail ' + last);
    assert.ok(Math.abs(hz - pitch * ratio) <= 4, label + ' pitch ' + hz);
    const width = rate / 20;
    let minRms = Infinity;
    for (let from = start + width; from < end - width; from += width) {
      let power = 0;
      for (let i = from; i < from + width; i++) power += sample(i) ** 2;
      minRms = Math.min(minRms, Math.sqrt(power / width));
    }
    assert.ok(minRms > 1000, label + ' minimum 50 ms RMS ' + minRms);
    return { first, last, hz, minRms: Math.round(minRms), finalSample: sample(end - 1) };
  });
  assert.ok(rms(signal, 0, onset - 0.01) <= 1, name + ' pre-roll');
  assert.ok(rms(signal, onset + 1.01, onset + 1.2) <= 1, name + ' post-roll');
  console.log(name, channels);
  return channels;
}

function stretchBoundaries(layout) {
  const study = readFileSync(
    new URL('../fixtures/scheduled-stretch-boundaries.blue', import.meta.url),
    'utf8',
  );
  const input = wave(true);
  writeFileSync(source, input);
  // Beats 0 to 2 take 1 second at 120 BPM or 1.5 seconds when
  // seconds per beat ramp linearly from 0.5 to 1. Beat 3 ends the pass.
  for (const [curve, onset] of [
    ['CONSTANT', 1],
    ['LINEAR', 1.5],
  ]) {
    for (const [mode, ratio] of [
      ['sync', 1],
      ['repitch', 0.5],
    ]) {
      const name = curve + '-' + mode;
      const xml = study.replace('LINEAR', curve).replace('sync', mode);
      const { reference, native } = compile(name, xml, layout);
      observe(name + '-electron', render(name + '-electron', reference), onset, ratio);
      const measured = observe(name + '-rust', render(name + '-rust', native), onset, ratio);
      // Both selected channels end on a nonzero sample. Electron applies
      // closing silence, while the Rust Re-Pitch reader retains that sample.
      if (mode === 'repitch') {
        for (const [ch, channel] of measured.entries()) {
          const expected = input.readInt16LE(44 + (rate * 0.75 - 1) * 4 + ch * 2);
          assert.equal(channel.last, (onset + 1) * rate - 1, name);
          assert.ok(Math.abs(channel.finalSample - expected) <= 1, name + ' final sample ' + ch);
        }
      }
      for (const delta of [0.01, 1 / rate]) {
        compile(
          name + '-late-' + delta,
          xml.replace('beat="2"', `beat="${2 + delta}"`),
          layout,
          true,
        );
        compile(
          name + '-early-' + delta,
          xml.replace('beat="3"', `beat="${3 - delta}"`),
          layout,
          true,
        );
      }
    }
  }
}

try {
  writeFileSync(source, wave());
  const layout = createAudioLayoutManifest({
    'source.wav': {
      filePath: 'source.wav',
      status: 'verified',
      channels: 2,
      sampleRate: rate,
      duration: 1,
    },
  });
  for (const curve of ['CONSTANT', 'LINEAR']) {
    const clip = (
      beat,
    ) => `<audioClip><name>Original ${beat}</name><audioFile>source.wav</audioFile>
      <numChannels>2</numChannels><fileStart>0.125</fileStart><startTime>${beat}</startTime>
      <subjectiveDuration type="SECONDS"><totalSeconds>0.4</totalSeconds></subjectiveDuration>
      <audioTiming version="1" mode="original" endSeconds="0.525"/></audioClip>`;
    const xml = fixture
      .replace(/<audioClip>[\s\S]*?<\/audioClip>/, clip(0.2) + clip(0.4))
      .replace(
        '<score trackLayerMuteSoloMode="audio">',
        `$&<timeContext><tempoMap><enabled>true</enabled>
        <tempoPoint beat="0" tempo="60" curve="${curve}"/>
        <tempoPoint beat="0.45" tempo="60.01"/></tempoMap></timeContext>`,
      )
      .replace('<renderStartTime>1.25</renderStartTime>', '<renderStartTime>0</renderStartTime>')
      .replace('<renderEndTime>1.625</renderEndTime>', '<renderEndTime>0.9</renderEndTime>');
    const { reference, native } = compile(curve, xml, layout);
    const referenceAudio = render(curve + '-electron', reference);
    const nativeAudio = render(curve + '-rust', native);
    assert.ok(referenceAudio.equals(nativeAudio), curve + ': Rust and Electron PCM differ');
    assert.ok(rms(nativeAudio, 0.05, 0.12) <= 1, curve + ': expected silence at start');
    assert.ok(rms(nativeAudio, 0.26, 0.33) > 1000, curve + ': first clip missing');
    assert.ok(rms(nativeAudio, 0.47, 0.54) > 1000, curve + ': overlap missing');
    assert.ok(rms(nativeAudio, 0.67, 0.74) > 1000, curve + ': second clip missing');
    console.log(curve + ': Electron and Rust match for ' + nativeAudio.length / 4 + ' PCM frames');
  }
  stretchBoundaries(layout);
} finally {
  rmSync(directory, { recursive: true, force: true });
}
