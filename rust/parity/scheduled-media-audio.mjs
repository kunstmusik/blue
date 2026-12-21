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

function wave() {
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
    const sample = Math.round(3500 * Math.sin((2 * Math.PI * 439 * i) / rate));
    data.writeInt16LE(sample, 44 + i * 4);
    data.writeInt16LE(-sample, 46 + i * 4);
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
    const project = join(directory, curve + '.blue');
    writeFileSync(project, xml);
    const parsed = readProjectXml(xml);
    assert.ok(parsed.ok, JSON.stringify(parsed.diagnostics));
    const reference = parsed.value.toDiskCSD(undefined, layout);
    const native = execFileSync(host, ['--audio-root', directory, '--disk', project], {
      encoding: 'utf8',
      timeout: 20_000,
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    const referenceAudio = render(curve + '-electron', reference);
    const nativeAudio = render(curve + '-rust', native);
    assert.ok(referenceAudio.equals(nativeAudio), curve + ': Rust and Electron PCM differ');
    assert.ok(rms(nativeAudio, 0.05, 0.12) <= 1, curve + ': expected silence at start');
    assert.ok(rms(nativeAudio, 0.26, 0.33) > 1000, curve + ': first clip missing');
    assert.ok(rms(nativeAudio, 0.47, 0.54) > 1000, curve + ': overlap missing');
    assert.ok(rms(nativeAudio, 0.67, 0.74) > 1000, curve + ': second clip missing');
    console.log(curve + ': Electron and Rust match for ' + nativeAudio.length / 4 + ' PCM frames');
  }
} finally {
  rmSync(directory, { recursive: true, force: true });
}
