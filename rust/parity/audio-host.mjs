import assert from 'node:assert/strict';
import { readFileSync, realpathSync, writeFileSync } from 'node:fs';
import { join, toNamespacedPath } from 'node:path';

// Two seconds of PCM16 silence. The legacy reference embeds the source path
// directly, so give every compiler the same resolved file in this fixture.
function silentWav(directory, name, channels) {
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
  const file = join(directory, name);
  writeFileSync(file, wav);
  const path = toNamespacedPath(realpathSync.native(file));
  return { kind: 'audio', path, channels, sampleRate, frames };
}

export function audioCase(directory, exampleXml) {
  const reply = silentWav(directory, 'host audio.wav', 2);
  const { path } = reply;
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
  return { xml, request, reply };
}

export function trackAudioCases(directory) {
  const xml = readFileSync(
    new URL('../crates/blue-data/tests/mixer-track-audio.blue', import.meta.url),
    'utf8',
  );
  const audio = {
    'mono.wav': silentWav(directory, 'mono.wav', 1),
    'stereo.wav': silentWav(directory, 'stereo.wav', 2),
  };
  const use = (name, xml, mono, requests = ['mono.wav', 'stereo.wav']) => ({
    name,
    xml,
    mono,
    audio,
    log: requests.map((path) => 'audio:' + path),
  });
  const clip = (name, channels, start = 4) =>
    `<audioClip><audioFile>${name}</audioFile><numChannels>${channels}</numChannels><startTime>${start}</startTime><duration>1</duration><looping>false</looping></audioClip>`;
  const add = (content) => xml.replace('</track>', content + '</track>');
  const bounded = add(clip('later.wav', 0, 12)).replace(
    '</blueData>',
    '<renderEndTime>4</renderEndTime></blueData>',
  );
  const later = {
    filePath: 'later.wav',
    channels: 1,
    sampleRate: audio['mono.wav'].sampleRate,
    frameCount: audio['mono.wav'].frames,
  };
  const effect = (bin, enabled) =>
    xml.replace(
      `<effectsChain bin="${bin}"/>`,
      `<effectsChain bin="${bin}"><effect><name>Splitter</name><enabled>${enabled}</enabled><numIns>2</numIns><numOuts>2</numOuts><code>aout1 = ain1&#10;aout2 = -ain2</code></effect></effectsChain>`,
    );
  return [
    use('verified mono and stereo tracks', xml, true),
    use('two clips from verified mono media', add(clip('mono.wav', 1)), true, [
      'mono.wav',
      'mono.wav',
      'stereo.wav',
    ]),
    use('mixed clips on one track', add(clip('stereo.wav', 2)), false, [
      'mono.wav',
      'stereo.wav',
      'stereo.wav',
    ]),
    use(
      'non-clip item inhibits mono',
      add('<soundObject type="Comment"><commentText>Other item</commentText></soundObject>'),
      false,
    ),
    use('bypassed pre effect leaves mono eligible', effect('pre', false), true),
    use('enabled post effect inhibits mono', effect('post', true), false),
    {
      ...use('unverified later clip retains stereo treatment', bounded, false),
      extraObservation: { ...later, status: 'missing' },
    },
    {
      ...use('verified later mono clip seeds bounded render layout', bounded, true),
      extraObservation: { ...later, status: 'verified' },
      audioLayout: { 'later.wav': 1, 'mono.wav': 2 },
      prepareNative: () => silentWav(directory, 'later.wav', 1),
    },
    use(
      'mono project output folds stereo without applying law',
      xml.replace('<channels>2', '<channels>1').replace('<diskChannels>2', '<diskChannels>1'),
      false,
    ),
  ];
}

// The Rust host specializes simple readers from validated replies. The reference
// emits both reader branches and chooses one at Csound runtime. Compare route,
// downmix, panner and output stages instead of the reader implementation text.
function routingAndPanning(csd) {
  const output = Number(csd.match(/^nchnls=(\d+)$/m)?.[1]);
  const [readers, mixer] = csd.split(/\binstr BlueMixer\b/);
  assert.ok(mixer);
  assert.doesNotMatch(readers, /^\s*out[s]?[c]?\s/m);
  const writes = [...readers.matchAll(/^\s*(ga_bluemix_\d_\d) (?:\+=|=)/gm)].map((m) => m[1]);
  return {
    output,
    readerBuses: [...new Set(writes)].sort(),
    upmix: readers.includes('/ sqrt(2)'),
    downmix: /\(a\w+ \+ a\w+\) \* 0\.5/.test(readers),
    monoLaw: mixer.match(/\$BLUE_MIXER_CALC_PAN_GAINS\([^\n]+?'k_pan_l'k_pan_r'(.+?)\)/)?.[1],
    compensations: [
      ...mixer.matchAll(/^ga_bluemix_\d_\d \*= 1\.4142135623730951 \* k_pan_[lr]$/gm),
    ].map((m) => m[0]),
    routes: [...mixer.matchAll(/^ga_bluesub_Master_\d\s+\+=\s+ga_bluemix_\d_\d$/gm)].map((m) =>
      m[0].replaceAll(/\s+/g, ' '),
    ),
    device: mixer.match(/^outc .+$/m)?.[0],
    panEnabled: csd.includes('BLUE_MIXER_CALC_PAN_GAINS'),
    metered: csd.includes('kMeter_'),
  };
}

export function verifyTrackAudio(
  reference,
  { name, xml, audio, mono, extraObservation },
  disk,
  csd,
) {
  const report = reference.readProjectXml(xml);
  assert.ok(report.ok, JSON.stringify(report.diagnostics));
  const observations = new Map(
    Object.entries(audio).map(([path, { channels, sampleRate, frames }]) => [
      path,
      { filePath: path, status: 'verified', channels, sampleRate, frameCount: frames },
    ]),
  );
  if (extraObservation) observations.set(extraObservation.filePath, extraObservation);
  const compile = (manifest) =>
    disk ? report.value.toDiskCSD(undefined, manifest) : report.value.toCSD(undefined, manifest);
  assert.throws(() => compile(), /Missing audio layout observation/);
  const expected = routingAndPanning(compile({ observations }));
  const label = `${name} (${disk ? 'disk' : 'realtime'})`;
  assert.equal(expected.compensations.length, mono ? 2 : 0, label);
  assert.equal(expected.downmix, expected.output === 1, label);
  assert.equal(expected.upmix, expected.output === 2, label);
  assert.equal(expected.panEnabled, expected.output === 2, label);
  assert.equal(expected.metered, false, label);
  assert.deepEqual(routingAndPanning(csd), expected, label);
}
