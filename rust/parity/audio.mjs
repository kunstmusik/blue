// Optional host check for selected, self-contained projects. Never opens a DAC.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { isAbsolute, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { referenceRequire } from './reference-build.mjs';
import { projectCases } from './project-reference.mjs';
import { projectSuite } from './project-suite.mjs';
import {
  effectCopyCaseName,
  mixerReference,
  routingCaseName,
  sendCaseName,
  verifyMixer,
} from './mixer52.mjs';
import { exerciseProjects } from './exercise.mjs';
import { executable, expected, scripted, scriptFile } from './host-reference.mjs';
import { BlueProject } from '../js/index.mjs';
import { quickJSHost } from './quickjs-host.mjs';

const engine = process.env.BLUE_ENGINE_PATH;
assert.ok(
  engine && isAbsolute(engine),
  'Set BLUE_ENGINE_PATH to the absolute Blue Engine binary path',
);
const require = createRequire(import.meta.url);
const { readProjectXml } = referenceRequire('index.js');
const { Project } = require('../target/node/blue_data_wasm.js');
const cases = [
  'routed source bus and tail',
  'ordered classic and modern effect UDOs',
  'muted source with readback',
  'BlueX7 direct controls and inline algorithm',
  'historical absolute ramp',
  'address second nested score',
  'tracker tones with line gain',
  'automated Machine tone',
  'address second assigned instrument',
  'JMask segment tones',
  'tracker keyboard two-degree scale',
  'tracker reordered keyboard columns',
].map((name) => {
  const fixture = projectCases.find((c) => c.name === name);
  assert.ok(fixture?.compile, name);
  return { ...fixture, playback: false, runtime: false };
});
const mixerSuite = projectSuite((_family, name) =>
  [effectCopyCaseName, routingCaseName, sendCaseName].includes(name),
);
const meterSuite = projectSuite(
  (family, name) =>
    family === 'playback' &&
    (name.startsWith('meters stereo ') || name.startsWith('meters colliding ')),
);
const meterCases = meterSuite.cases.filter((c) => c.meters);
assert.equal(meterCases.length, 2);
const copyCase = mixerSuite.cases.find(({ name }) => name === effectCopyCaseName);
const routingCase = mixerSuite.cases.find(({ name }) => name === routingCaseName);
const sendCase = mixerSuite.cases.find(({ name }) => name === sendCaseName);
assert.ok(copyCase && routingCase && sendCase);
const postStep = sendCase.mixerSteps.findIndex(
  ({ op, changed }) =>
    changed && op.type === 'moveSend' && op.target === 'manual' && op.tap === 'post',
);
assert.ok(postStep >= 0);
const postSendCase = {
  ...sendCase,
  name: sendCase.name + ' post-fader reload',
  prefix: sendCase.prefix + '-post',
  mixerSteps: sendCase.mixerSteps.slice(0, postStep + 1),
};
const referenceFor = (item) =>
  mixerReference(item.name, item.xml, item.mixerSteps, (xml) => {
    const input = readProjectXml(xml);
    assert.ok(input.ok, JSON.stringify(input.diagnostics));
    return input.value;
  });
const copyReference = referenceFor(copyCase);
const routingReference = referenceFor(routingCase);
const sendReference = referenceFor(sendCase);
const postSendReference = referenceFor(postSendCase);
const suffix = process.platform === 'win32' ? '.exe' : '';
const host = fileURLToPath(
  new URL('../target/debug/examples/project_xml' + suffix, import.meta.url),
);
const native = JSON.parse(
  execFileSync(host, [], {
    input: JSON.stringify([...cases, copyCase, routingCase, sendCase, postSendCase, ...meterCases]),
    maxBuffer: 32 * 1024 * 1024,
    encoding: 'utf8',
  }),
);

// Compare PCM without container metadata such as creation dates.
function pcm(wav) {
  assert.equal(wav.toString('ascii', 0, 4), 'RIFF');
  assert.equal(wav.toString('ascii', 8, 12), 'WAVE');
  let stereo16 = false;
  for (let i = 12; i + 8 <= wav.length;) {
    const id = wav.toString('ascii', i, i + 4);
    const size = wav.readUInt32LE(i + 4);
    i += 8;
    assert.ok(size <= wav.length - i);
    if (id === 'fmt ') {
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

const dir = mkdtempSync(join(tmpdir(), 'blue-audio-'));
function render(file, csd) {
  const input = join(dir, file + '.csd');
  const output = join(dir, file + '.wav');
  writeFileSync(input, csd);
  execFileSync(engine, ['--run-csound', '--', '-W', '-s', '-o', output, input], {
    cwd: dir,
    stdio: 'pipe',
    timeout: 30_000,
  });
  return pcm(readFileSync(output));
}

function verifyEffectCopyAudio() {
  const fromNative = native[cases.length];
  const [fromWasm] = exerciseProjects(Project, [copyCase], mixerSuite.setup);
  verifyMixer(fromNative, copyReference, 'Effect copies / Native Rust');
  verifyMixer(fromWasm, copyReference, 'Effect copies / Node WASM');

  let previous = render('effects-original', copyReference.mixer.before.csd.toDiskCSD);
  for (const [index, { op, changed }] of copyCase.mixerSteps.entries()) {
    if (!changed) continue;
    const csd = copyReference.mixer.steps[index].csd.toDiskCSD;
    const samples = render('effects-ts-' + index, csd);
    assert.ok(
      samples.some((sample) => sample !== 0),
      'Silent effect copy at ' + index,
    );
    for (const [host, result] of [
      ['native', fromNative],
      ['wasm', fromWasm],
    ]) {
      assert.ok(
        render('effects-' + host + '-' + index, result.mixer.steps[index].csd.toDiskCSD).equals(
          samples,
        ),
        'Effect copies / ' + host + ' PCM at ' + index,
      );
    }
    if (op.type === 'editEffect')
      assert.ok(!samples.equals(previous), 'Independent edit must change PCM: ' + op.target);
    previous = samples;
  }
  console.log('Independent effect copies match offline PCM across TypeScript, Rust and WASM');
}

function verifyRoutingAudio() {
  const fromNative = native[cases.length + 1];
  const [fromWasm] = exerciseProjects(Project, [routingCase], mixerSuite.setup);
  verifyMixer(fromNative, routingReference, 'Mixer routing / Native Rust');
  verifyMixer(fromWasm, routingReference, 'Mixer routing / Node WASM');
  const reference = routingReference.mixer;
  let previous = render('routing-original', reference.before.csd.toDiskCSD);
  for (const [index, { op, changed }] of routingCase.mixerSteps.entries()) {
    if (!changed) continue;
    const samples = render('routing-ts-' + index, reference.steps[index].csd.toDiskCSD);
    assert.ok(
      samples.some((value) => value !== 0),
      'Silent routing edit ' + index,
    );
    for (const [host, result] of [
      ['native', fromNative],
      ['wasm', fromWasm],
    ]) {
      assert.ok(
        render('routing-' + host + '-' + index, result.mixer.steps[index].csd.toDiskCSD).equals(
          samples,
        ),
        'Mixer routing / ' + host + ' PCM at ' + index,
      );
    }
    if (op.type === 'renameSubchannel') assert.ok(samples.equals(previous), 'Rename changed PCM');
    if (
      op.type === 'removeSubchannel' ||
      (op.type === 'setOutput' && op.target === 'channel:source')
    )
      assert.ok(!samples.equals(previous), 'Rerouting must change PCM');
    previous = samples;
  }
  for (const [host, result] of [
    ['ts', routingReference],
    ['native', fromNative],
    ['wasm', fromWasm],
  ]) {
    assert.ok(
      render('routing-reopen-' + host, result.mixer.reopened.csd.toDiskCSD).equals(previous),
      'Mixer routing / ' + host + ' reload PCM',
    );
  }
  console.log('Mixer topology edits and reload match offline PCM across TypeScript, Rust and WASM');
}

function verifySendAudio() {
  const [fromNative, postFromNative] = native.slice(cases.length + 2);
  const [fromWasm, postFromWasm] = exerciseProjects(
    Project,
    [sendCase, postSendCase],
    mixerSuite.setup,
  );
  verifyMixer(fromNative, sendReference, 'Mixer sends / Native Rust');
  verifyMixer(fromWasm, sendReference, 'Mixer sends / Node WASM');
  verifyMixer(postFromNative, postSendReference, 'Post send reload / Native Rust');
  verifyMixer(postFromWasm, postSendReference, 'Post send reload / Node WASM');

  const snapshots = (item, postItem) => {
    const { before, steps, reopened } = item.mixer;
    const after = (predicate) => {
      const index = sendCase.mixerSteps.findIndex(({ op, changed }) => changed && predicate(op));
      assert.ok(index >= 0);
      return steps[index];
    };
    return {
      before,
      pre: after((op) => op.type === 'setSendAmount' && op.amount === 0.625),
      post: steps[postStep],
      postReopened: postItem.mixer.reopened,
      zero: after((op) => op.type === 'setSendAmount' && op.amount === 0),
      diverted: after(
        (op) => op.type === 'setSendDestination' && op.destination === 'channel:monitor',
      ),
      restored: after((op) => op.type === 'setSendDestination' && op.destination === 'channel:bus'),
      reopened,
    };
  };
  const renderSnapshots = (host, item, postItem) =>
    Object.fromEntries(
      Object.entries(snapshots(item, postItem)).map(([name, { csd }]) => [
        name,
        render('send-' + host + '-' + name, csd.toDiskCSD),
      ]),
    );
  const expected = renderSnapshots('ts', sendReference, postSendReference);
  for (const [host, item, postItem] of [
    ['native', fromNative, postFromNative],
    ['wasm', fromWasm, postFromWasm],
  ]) {
    assert.deepEqual(
      renderSnapshots(host, item, postItem),
      expected,
      'Mixer send / ' + host + ' PCM',
    );
  }
  const peak = (samples) => {
    let maximum = 0;
    for (let i = 0; i < samples.length; i += 2)
      maximum = Math.max(maximum, Math.abs(samples.readInt16LE(i)));
    return maximum;
  };
  // The soloed return is the only audible path. The post tap wears the -24 dB source fader.
  const predicted = 32768 * 0.16 * 0.625 * 0.25 * 0.75;
  assert.ok(Math.abs(peak(expected.pre) - predicted) <= 1, 'Pre send gain');
  assert.ok(Math.abs(peak(expected.post) - predicted * 10 ** (-24 / 20)) <= 1, 'Post send gain');
  assert.ok(expected.before.equals(expected.zero), 'Zero send must suppress the wet signal');
  assert.ok(
    expected.before.equals(expected.diverted),
    'Retargeting to a nonsoloed return must be silent',
  );
  assert.equal(peak(expected.before), 0, 'Soloed return must suppress the dry signal');
  assert.ok(expected.restored.equals(expected.pre), 'Retargeting back must restore the wet signal');
  assert.ok(expected.reopened.equals(expected.pre), 'Saved pre send must restore the same audio');
  assert.ok(
    expected.postReopened.equals(expected.post),
    'Saved post send must restore the same audio',
  );
  console.log(
    'Pre and post send gain, silent dry path and reload match across TypeScript, Rust and WASM',
  );
}

// Read back published values inside a disposable instrumented copy. The
// unchanged CSD has already been rendered separately for the PCM comparison.
function verifyMeterSignals({ csdText, meterBindingMap }, stem, collision) {
  const { entries, nchnls } = meterBindingMap;
  assert.equal(nchnls, 2);
  const probes = ['rms', 'peak'].flatMap((kind) =>
    entries.flatMap(({ csdKey }, strip) =>
      [0, 1].map((lane) => ({
        strip,
        lane,
        kind,
        name: 'bm_meter_' + kind + '_' + csdKey + '_' + lane,
      })),
    ),
  );
  const log = stem + '-taps.txt';
  const probe = [
    ...probes.map(({ name }, i) => 'kProbe' + i + ' chnget "' + name + '"'),
    'if kMeterTrig == 1 then',
    ...probes.map((_, i) => '  fprintks "' + log + '", "' + i + ' %f\\n", kProbe' + i),
    'endif',
  ].join('\n');
  const monitored = csdText.replace(
    /(\binstr BlueMixer\b[\s\S]*?)(\bendin\b)/,
    '$1' + probe + '\n$2',
  );
  assert.notEqual(monitored, csdText);
  render(stem + '-probe', monitored);
  const peaks = probes.map(() => 0);
  const counts = probes.map(() => 0);
  for (const line of readFileSync(join(dir, log), 'utf8').trim().split(/\r?\n/)) {
    const [index, value] = line.trim().split(/\s+/).map(Number);
    assert.ok(Number.isInteger(index) && probes[index] && Number.isFinite(value) && value >= 0);
    peaks[index] = Math.max(peaks[index], value);
    counts[index]++;
  }
  assert.ok(counts[0] > 2 && counts.every((count) => count === counts[0]));
  const levels = (strip, kind) =>
    probes.flatMap((p, i) => (p.strip === strip && p.kind === kind ? [peaks[i]] : []));
  const sub = entries.flatMap(({ kind }, i) => (kind === 'sub' ? [i] : []));
  assert.equal(sub.length, 2);
  for (const kind of ['peak', 'rms']) {
    const [a, b] = sub.map((i) => levels(i, kind));
    const master = levels(entries.length - 1, kind);
    assert.ok(
      master.every((v) => v > 0),
      'silent Master',
    );
    if (collision) {
      // A receives 0.16 directly plus 0.04 via B. Right inputs are half-scale.
      for (const lane of [0, 1]) {
        const scale = (lane ? 0.5 : 1) * (kind === 'rms' ? Math.SQRT1_2 : 1);
        assert.ok(Math.abs(a[lane] - 0.2 * scale) < 0.002, kind + ' A ' + a);
        assert.ok(Math.abs(b[lane] - 0.04 * scale) < 0.001, kind + ' B ' + b);
      }
    } else {
      assert.deepEqual(levels(0, kind), [0, 0], 'muted track');
      assert.deepEqual(levels(2, kind), [0, 0], 'solo-excluded dry signal');
      const active = levels(1, kind);
      for (const lane of [0, 1]) {
        const target = (lane ? 0.02 : 0.04) * (kind === 'rms' ? Math.SQRT1_2 : 1);
        assert.ok(Math.abs(active[lane] - target) < 0.001, 'active track ' + kind + ' ' + active);
        // The Pre send contributes an equal signal to the soloed return.
        assert.ok(Math.abs(a[lane] - target * 2) < 0.002, 'wet ' + kind + ' ' + a);
      }
      assert.deepEqual(a, b, 'return forwarding');
    }
  }
  console.log(
    stem,
    counts[0],
    'windows, return peaks',
    sub.map((i) => levels(i, 'peak')),
  );
}

function verifyMeterAudio() {
  const wasm = exerciseProjects(Project, meterCases, meterSuite.setup);
  const rust = native.slice(-meterCases.length);
  for (const [i, { name, xml }] of meterCases.entries()) {
    const collision = name.startsWith('meters colliding ');
    const stem = collision ? 'meters-collision' : 'meters-sends';
    const plain = readProjectXml(xml).value.toCSD();
    const expected = render(stem + '-plain', plain);
    assert.ok(
      expected.some((sample) => sample !== 0),
      name,
    );
    for (const [host, { meters }] of [
      ['rust', rust[i]],
      ['wasm', wasm[i]],
    ]) {
      assert.equal(meters.ordinary.realtime.csdText, plain);
      const rendered = render(stem + '-' + host, meters.metered.realtime.csdText);
      assert.ok(expected.equals(rendered), name + ' ' + host + ' meter PCM');
    }
    assert.deepEqual(rust[i].meters.metered.realtime, wasm[i].meters.metered.realtime, name);
    verifyMeterSignals(rust[i].meters.metered.realtime, stem, collision);
  }
}

try {
  let keyboardReference;
  const peaks = cases.map(({ xml, prefix, name, nested, edit, instrumentText }, i) => {
    const model = readProjectXml(xml).value;
    const expected = model.toDiskCSD();
    const project = new Project();
    try {
      assert.ok(JSON.parse(project.loadXml(xml, name, prefix)).ok);
      const reference = render(i + '-ts', expected);
      for (const [target, csd] of [
        ['native', native[i].csd[0].toDiskCSD],
        ['wasm', project.toDiskCSD()],
      ]) {
        assert.equal(csd, expected, name + ' ' + target + ' CSD');
        assert.ok(render(i + '-' + target, csd).equals(reference), name + ' ' + target + ' PCM');
      }
      if (nested) {
        model.getProjectProperties().title = edit.title;
        model.getScore()[0][0][1][0][0].setScoreText(edit.scoreText);
        const id = JSON.parse(project.scoreTargets())[1].id;
        project.applyPatch(project.patch(id, JSON.stringify(edit)));
        const edited = render('nested-edited-ts', model.toDiskCSD());
        const boundary = 2 * 44100 * 4; // The second stereo 16-bit phrase starts at 2 s.
        assert.ok(edited.subarray(0, boundary).equals(reference.subarray(0, boundary)));
        assert.ok(!edited.subarray(boundary).equals(reference.subarray(boundary)));
        for (const [target, csd] of [
          ['native', native[i].csd[2].toDiskCSD],
          ['wasm', project.toDiskCSD()],
        ]) {
          assert.equal(csd, model.toDiskCSD());
          assert.ok(render('nested-edited-' + target, csd).equals(edited), target + ' edited PCM');
        }
        console.log('Edited nested phrase matches across engines, first two seconds unchanged');
      }
      if (instrumentText !== undefined) {
        model.getProjectProperties().title = edit.title;
        model.getScore()[0][0][0].setScoreText(edit.scoreText);
        model.getArrangement().getInstrument(1).setText(instrumentText);
        const target = JSON.parse(project.instrumentTargets())[1].id;
        project.edit(JSON.stringify({ ...edit, instrument: { target, text: instrumentText } }));
        const edited = render('instrument-edited-ts', model.toDiskCSD());
        assert.ok(edited.some((byte) => byte !== 0) && !edited.equals(reference));
        for (const [target, csd] of [
          ['native', native[i].csd[2].toDiskCSD],
          ['wasm', project.toDiskCSD()],
        ]) {
          assert.equal(csd, model.toDiskCSD());
          assert.ok(
            render('instrument-edited-' + target, csd).equals(edited),
            target + ' instrument PCM',
          );
        }
        console.log('Edited second instrument and score match across engines');
      }
      let peak = 0;
      for (let j = 0; j < reference.length; j += 2)
        peak = Math.max(peak, Math.abs(reference.readInt16LE(j)));
      if (name === 'tracker keyboard two-degree scale') {
        keyboardReference = reference;
        for (const [row, hz] of [220, 330, 440].entries()) {
          let rising = 0;
          const start = row * 22050 + 4410;
          for (let i = start; i < start + 13230; i++) {
            if (reference.readInt16LE(i * 4) <= 0 && reference.readInt16LE((i + 1) * 4) > 0)
              rising++;
          }
          assert.ok(Math.abs(rising - hz * 0.3) <= 1, 'Tracker pitch at row ' + row);
        }
        assert.ok(
          reference.subarray(70560 * 4, 83790 * 4).length === (83790 - 70560) * 4 &&
            reference.subarray(70560 * 4, 83790 * 4).every((b) => b === 0),
          'Tracker OFF must silence the final row',
        );
      }
      if (name === 'tracker reordered keyboard columns') {
        assert.ok(
          keyboardReference && reference.equals(keyboardReference),
          'Tracker reorder changed note fields',
        );
      }
      if (name === 'JMask segment tones') {
        assert.ok(peak > 0, 'Silent JMask segment');
        assert.doesNotMatch(expected, /i1\s+0\.0\s+2\s+440\s+0\.2/);
      }
      if (name === 'automated Machine tone') {
        const peakAt = (start) => {
          let sample = 0;
          for (let frame = start; frame < start + 4410; frame++) {
            sample = Math.max(sample, Math.abs(reference.readInt16LE(frame * 4)));
          }
          return sample;
        };
        const middle = peakAt(41895);
        assert.ok(middle > 6 * peakAt(0) && middle > 6 * peakAt(83790), 'Missing gain envelope');
      }
      console.log(name, reference.length / 4, 'frames, peak', peak);
      return peak;
    } finally {
      project.free();
    }
  });
  const [bus, chain, muted, synth, ramp, nested, tracker, machine] = peaks;
  assert.ok(bus > 0 && synth > 0 && ramp > 0 && nested > 0 && tracker > 0 && machine > 0);
  assert.ok(Math.abs(bus * 0.25 - chain) <= 1);
  assert.equal(muted, 0);
  verifyEffectCopyAudio();
  verifyRoutingAudio();
  verifySendAudio();
  verifyMeterAudio();

  const disk = await expected(scripted, true);
  assert.match(disk, /^i1\t0\.0\t2\t440\t0\.2$/m);
  const fromCli = execFileSync(executable, ['--javascript', '--disk', scriptFile], {
    encoding: 'utf8',
  });
  const data = createRequire(new URL('../../packages/blue-data/package.json', import.meta.url));
  const module = await data('quickjs-emscripten').getQuickJS();
  const doc = new BlueProject({ Project });
  try {
    assert.ok(doc.load(scripted, 'scripted.blue', 'fixture').ok);
    const fromWasm = await doc.compile({ disk: true, openSession: quickJSHost(module) });
    const samples = render('js-reference', disk);
    assert.ok(
      samples.some((value) => value !== 0),
      'Silent scripted fixture',
    );
    for (const [host, csd] of [
      ['native', fromCli],
      ['wasm', fromWasm],
    ]) {
      assert.equal(csd, disk);
      assert.ok(render('js-' + host, csd).equals(samples), 'Scripted PCM ' + host);
    }
    console.log('Shared JavaScript session', samples.length / 4, 'frames');

    // Exercise the actual helper only when explicitly selected. These programs
    // implement the same deterministic score as our JavaScript reference.
    const jar = process.env.BLUE_JAVA_JAR;
    if (jar) {
      const instrument = String.raw`instrument = ('ifreq = p4\n'
    'iamp = p5 * 1\n'
    'aenv linseg 0, 0.01, 1, p3 - 0.02, 1, 0.01, 0\n'
    'aout poscil aenv * iamp, ifreq\n'
    'outs aout, aout')`;
      for (const [language, code] of [
        [
          'Python',
          `count = globals().get('count', 0) + 1
score = 'i1 0 %d %d 0.2' % (blueDuration, 220 * count)`,
        ],
        [
          'Clojure',
          `(defonce plays (atom 0))
(swap! plays inc)
(def score (str "i1 0 2 " (* 220 @plays) " 0.2"))`,
        ],
      ]) {
        const tag = language.toLowerCase() + 'Code';
        const xml = scripted
          .replace('JavaScriptInstrument', 'PythonInstrument')
          .replace(
            /<instrumentText>[\s\S]*?<\/instrumentText>/,
            '<instrumentText>' + instrument + '</instrumentText>',
          )
          .replace('JavaScriptObject', language + 'Object')
          .replace(
            /<javaScriptCode>[\s\S]*?<\/javaScriptCode>/,
            '<' + tag + '>' + code + '</' + tag + '>',
          );
        const file = join(dir, language + '.blue');
        writeFileSync(file, xml);
        const csd = execFileSync(executable, ['--java-jar', jar, '--disk', file], {
          encoding: 'utf8',
          timeout: 60_000,
        });
        assert.equal(csd, disk, language + ' CSD');
        assert.ok(render(language, csd).equals(samples), language + ' PCM');
        console.log(language, samples.length / 4, 'frames');
      }
    }
  } finally {
    doc.close();
  }
} finally {
  rmSync(dir, { recursive: true, force: true });
}
