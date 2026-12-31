import assert from 'node:assert/strict';
import { readFileSync, realpathSync, writeFileSync } from 'node:fs';
import { join, toNamespacedPath } from 'node:path';

// PCM16 silence with a fixed sample rate and a caller-controlled length.
// The legacy reference embeds the source path
// directly, so give every compiler the same resolved file in this fixture.
export function silentWav(directory, name, channels, frames = 16000) {
  const sampleRate = 8000;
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
  const xml = readFileSync(new URL('../fixtures/mixer-track-audio.blue', import.meta.url), 'utf8');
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
  const loopPaths = ['loop mono.wav', 'loop stereo.wav'];
  const loopXml = xml
    .replace('mono.wav', loopPaths[0])
    .replace('stereo.wav', loopPaths[1])
    .replaceAll('<duration>1</duration>', '<duration>3</duration>')
    .replace(
      '<looping>false</looping>',
      '<audioDuration>99</audioDuration><fileStart>2.125</fileStart><looping>true</looping>',
    )
    .replace(
      '<looping>false</looping>',
      '<audioDuration>99</audioDuration><fileStart>4.625</fileStart><looping>true</looping>',
    )
    .replace(
      '</blueData>',
      '<renderStartTime>0.75</renderStartTime><renderEndTime>3.25</renderEndTime></blueData>',
    );
  return [
    use('verified mono and stereo tracks', xml, true),
    ...['sync', 'repitch'].map((mode) => ({
      ...use(
        'calibrated Track excerpt ' + mode,
        xml.replace(
          '<numChannels>1</numChannels>',
          '<numChannels>1</numChannels><audioDuration>2</audioDuration><fileStart>0.25</fileStart>' +
            '<audioTiming version="1" mode="' +
            mode +
            '" sourceBpm="120" endSeconds="0.75"/>',
        ),
        true,
      ),
      calibrated: true,
    })),
    {
      ...use('short looping sources with file and render offsets', loopXml, true, loopPaths),
      looped: true,
      audio: {
        [loopPaths[0]]: silentWav(directory, loopPaths[0], 1, 4000),
        [loopPaths[1]]: silentWav(directory, loopPaths[1], 2, 4000),
      },
    },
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
  // Electron's stretch opcodes also contain optional input channel conversion.
  // Only the reader instruments determine the output channel conversion.
  const instruments = readers.replace(/^\s*opcode\b[\s\S]*?^\s*endop\b/gm, '');
  const writes = [...readers.matchAll(/^\s*(ga_bluemix_\d_\d) (?:\+=|=)/gm)].map((m) => m[1]);
  return {
    output,
    readerBuses: [...new Set(writes)].sort(),
    upmix: instruments.includes('/ sqrt(2)'),
    downmix: /\(a\w+ \+ a\w+\) \* 0\.5/.test(instruments),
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

function scoreEvents(csd) {
  const score = csd.split('<CsScore>')[1];
  assert.ok(score);
  return score
    .split('\n')
    .filter((line) => /^i\d+\s/.test(line))
    .map((line) => line.match(/"(?:\\.|[^"\\])*"|\S+/g))
    .filter((fields) => fields.length > 3);
}

function verifyLoopPhase(reference, rust, periods, label) {
  // The live TypeScript reader carries the raw file and render offsets.
  // Rust's streaming reader receives their equivalent first-pass position.
  const ts = scoreEvents(reference);
  const actual = scoreEvents(rust);
  assert.equal(ts.length, periods.length, label);
  assert.equal(actual.length, ts.length, label);
  assert.match(reference, /iwrap = p12/, label);
  assert.match(reference, /diskin2[^\n]+ifileStart, iwrap/, label);
  assert.equal([...rust.matchAll(/diskin2[^\n]+, 1, p4, 1$/gm)].length, ts.length, label);
  const bounds = [];
  for (const [index, fields] of ts.entries()) {
    assert.equal(Number(fields[11]), 1, label);
    assert.equal(actual[index].length, 4, label);
    const start = Number(fields[1]);
    const duration = Number(fields[2]);
    const phase = (Number(fields[4]) + Number(fields[5])) % periods[index];
    assert.deepEqual(actual[index].slice(1).map(Number), [start, duration, phase], label);
    bounds.push([start, duration, phase]);
  }
  // Both loops cross EOF. The last release is the requested render boundary.
  assert.deepEqual(
    bounds,
    [
      [0, 2.25, 0.375],
      [1.25, 1.25, 0.125],
    ],
    label,
  );
}

export function verifyTrackAudio(
  reference,
  { name, xml, audio, mono, extraObservation, looped, calibrated },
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
  assert.throws(
    () => compile(),
    calibrated
      ? { code: 'MISSING_AUDIO_LAYOUT', filePath: 'mono.wav' }
      : /Missing audio layout observation/,
  );
  const referenceCsd = compile({ observations });
  const expected = routingAndPanning(referenceCsd);
  const label = `${name} (${disk ? 'disk' : 'realtime'})`;
  assert.equal(expected.compensations.length, mono ? 2 : 0, label);
  assert.equal(expected.downmix, expected.output === 1, label);
  assert.equal(expected.upmix, expected.output === 2, label);
  assert.equal(expected.panEnabled, expected.output === 2, label);
  assert.equal(expected.metered, false, label);
  assert.deepEqual(routingAndPanning(csd), expected, label);
  if (calibrated) {
    const timing = (score) => scoreEvents(score).map((fields) => fields.slice(1, 3).map(Number));
    const times = timing(referenceCsd);
    assert.equal(times.length, 2, label);
    assert.deepEqual(timing(csd), times, label);
  }
  if (looped) {
    const periods = Object.values(audio).map(({ frames, sampleRate }) => frames / sampleRate);
    verifyLoopPhase(referenceCsd, csd, periods, label);
  }
}
