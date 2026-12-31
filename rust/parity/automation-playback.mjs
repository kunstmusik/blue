import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { playback } from './playback4.mjs';
import { referenceRequire } from './reference-build.mjs';

const { getEngineAutomationPoints } = referenceRequire('automation/parameter-runtime.js');
const { readAudioClipScoreTempo } = referenceRequire('utilities/csd-render.js');

const study = readFileSync(new URL('../fixtures/automation-gain.blue', import.meta.url), 'utf8');
const gainId = 'study-gain';
const defaultPoints = [
  [0, -6],
  [2, -6],
  [4, -18],
  [6, -18],
];
const equalTimes = [
  [0, -6],
  [2, -6],
  [4, -18],
  [4, -12],
  [6, -12],
];
const tempoStep = [
  [0, 60, 'CONSTANT'],
  [2, 120, 'CONSTANT'],
];
const tempoRamp = [
  [0, 60, 'LINEAR'],
  [4, 120, 'CONSTANT'],
];

export function automationPlaybackCases({ add, replace }) {
  function pass(
    label,
    {
      resolution = '-1',
      start = 0,
      end = -1,
      points = defaultPoints,
      curve = 'LINEAR',
      tempo,
      global,
      samples = [],
      knot,
      reject,
    } = {},
  ) {
    let xml = replace(
      study,
      'bdresolution="-1" automationEnabled="false"',
      `bdresolution="${resolution}" automationEnabled="true" curve="${curve}"`,
    );
    xml = replace(
      xml,
      /<linePoint[\s\S]*?<\/line>/,
      points.map(([beat, value]) => `<linePoint x="${beat}" y="${value}"/>`).join('') + '</line>',
    );
    xml = replace(
      xml,
      '</blueData>',
      `<renderStartTime>${start}</renderStartTime><renderEndTime>${end}</renderEndTime></blueData>`,
    );
    if (tempo) {
      const entries = tempo.map(
        ([beat, bpm, shape]) => `<tempoPoint beat="${beat}" tempo="${bpm}" curve="${shape}"/>`,
      );
      xml = replace(
        xml,
        '<score>\n',
        '<score>\n<timeContext><tempoMap><enabled>true</enabled>' +
          entries.join('') +
          '</tempoMap></timeContext>',
      );
    }
    if (global)
      xml = replace(
        xml,
        '<arrangement>',
        `<globalOrcSco><globalSco>${global}</globalSco></globalOrcSco><arrangement>`,
      );
    add('automation playback ' + label, xml, { automationPlayback: { samples, knot, reject } });
  }

  pass('signed fractional restart and cut', {
    resolution: '-0.500',
    start: 3,
    end: 3.5,
    samples: [3, 3.25, 3.5],
  });
  pass('fractional equal times and fresh origin', {
    resolution: '0.2500',
    points: equalTimes,
    samples: [0, 2, 4, 6],
  });
  pass('continuous curve across step tempo', {
    start: 1,
    end: 3,
    tempo: tempoStep,
    points: [
      [0, -6],
      [4, -18],
      [6, -18],
    ],
    samples: [1, 1.5, 2, 2.5, 3],
    knot: 2,
  });
  pass('step curve across ramp tempo', {
    start: 3,
    end: 3.5,
    tempo: tempoRamp,
    curve: 'STEP',
    samples: [3, 3.25, 3.5],
  });
  pass('continuous curve across ramp rejects plan', {
    start: 3,
    end: 3.5,
    tempo: tempoRamp,
    reject: 'tempo ramp',
  });
  pass('standalone tempo uses a relative clock', {
    start: 3,
    end: 3.5,
    global: 't 0 120',
    samples: [3, 3.25, 3.5],
  });
  pass('standalone tempo over project map rejects plan', {
    start: 3,
    end: 3.5,
    tempo: tempoStep,
    global: 't 0 120',
    reject: 'competes',
  });
  pass('unqualified clock rejects plan', {
    global: 't 1 120',
    reject: 'clock disagrees with the project playhead',
  });
  pass('one-point automation keeps the lock', { start: 1, points: [[0, -6]] });
  pass('finished automation keeps the lock', { start: 6 });
}

export function automationPlaybackReference(project, { samples, knot, reject }) {
  const parameter = project.getMixer().getMaster().getLevelParameter();
  const result = playback(project.toRealtimePlaybackCSD(), project);
  const profile = result.parameters.find((item) => item.uniqueId === gainId);
  assert.ok(profile);
  const output = { profile, csd: result.csdText, resolution: parameter.getResolutionText() };
  if (reject) return { request: { sampleTimes: [] }, expected: { ...output, reject, probes: [] } };

  const score = result.csdText.split('<CsScore>')[1].split('</CsScore>')[0].trimEnd();
  const tempo = readAudioClipScoreTempo(score.replace(/\ne$/, ''));
  assert.ok(tempo, 'TypeScript playback did not emit a provable score clock');
  const { clock } = tempo;
  const start = project.getRenderStartTime();
  const end = project.getRenderEndTime();
  const elapsed = (beat) => clock.beatsToSeconds(beat - start);
  const probes = samples.map((beat) => ({
    beat,
    time: elapsed(beat),
    value: parameter.getValue(beat),
  }));
  const points =
    parameter.getPointCount() < 2
      ? []
      : getEngineAutomationPoints(parameter, start, { beatsToSeconds: elapsed });
  const firstPastCut = end > start ? points.findIndex((p) => p.time > elapsed(end)) : -1;
  if (firstPastCut !== -1) points.length = firstPastCut + 1;
  // The native elapsed-time curve adds a knot at a piecewise-constant tempo
  // change to retain the value of the reference beat curve on both sides.
  if (knot !== undefined) {
    const time = elapsed(knot);
    points.splice(
      points.findIndex((p) => p.time > time),
      0,
      { time, value: parameter.getValue(knot) },
    );
  }
  return {
    request: {
      sampleTimes: probes.map((probe) => probe.time),
      clock: {
        enabled: clock.isEnabled(),
        points: clock.getTempoPoints().map(({ beat, tempo, curveType }) => ({
          beat,
          bpm: tempo,
          curve: curveType,
        })),
      },
    },
    expected: {
      ...output,
      probes,
      points: points.length < 2 ? null : points.map(({ time, value }) => [time, value]),
    },
  };
}

export function verifyAutomationPlayback(actual, reference, host, label) {
  assert.deepEqual(actual.profile, reference.profile, label + ' numeric playback parameter');
  assert.equal(actual.csd, reference.csd, label + ' playback CSD');
  assert.equal(actual.resolution, reference.resolution, label + ' exact authored resolution');

  function close(actual, expected, context) {
    assert.ok(
      Number.isFinite(actual) &&
        Math.abs(actual - expected) <= 1e-12 * Math.max(1, Math.abs(expected)),
      `${label} ${context}: expected ${expected}, received ${actual}`,
    );
  }
  if (host !== 'Native Rust') {
    assert.equal(actual.beats.length, reference.probes.length, label + ' clock probe count');
    actual.beats.forEach((beat, i) => close(beat, reference.probes[i].beat, 'WASM clock beat'));
    return;
  }
  if (reference.reject) {
    assert.ok(
      actual.error?.includes(reference.reject),
      label + ' plan diagnostic: ' + actual.error,
    );
    return;
  }
  assert.equal(actual.beats.length, reference.probes.length, label + ' clock probe count');
  actual.beats.forEach((beat, i) => close(beat, reference.probes[i].beat, 'engine clock beat'));
  actual.transportBeats.forEach((beat, i) =>
    close(beat, reference.probes[i].beat, 'project playhead beat'),
  );
  const { control } = actual;
  assert.ok(actual.ownerMatches, label + ' owner binding');
  assert.equal(control.parameterId, gainId, label);
  assert.equal(control.channel, reference.profile.compilationVarName, label + ' engine channel');
  assert.equal(control.resolution, reference.resolution, label + ' exact plan resolution');
  assert.equal(control.value, reference.profile.value, label + ' start value');
  assert.equal(control.manualLocked, true, label + ' authored automation lock');
  if (!reference.points) {
    assert.equal(control.automation, null, label + ' effective fixed value');
    return;
  }
  assert.equal(control.automation.curve, reference.profile.curve, label);
  const points = control.automation.points;
  assert.equal(points.length, reference.points.length, label + ' retained point count');
  points.forEach(([time, value], i) => {
    close(time, reference.points[i][0], 'engine point time');
    close(value, reference.points[i][1], 'engine point value');
  });
  if (reference.profile.resolution > 0) return; // Numeric shape covers the quantized fixture.
  for (const { time, value } of reference.probes) {
    const after = points.findIndex(([at]) => at > time);
    const [from, initial] = after === -1 ? points.at(-1) : points[after - 1];
    if (after === -1 || control.automation.curve === 'STEP') {
      close(initial, value, 'engine curve value');
    } else {
      const [end, next] = points[after];
      close(
        initial + ((next - initial) * (time - from)) / (end - from),
        value,
        'engine curve value',
      );
    }
  }
}
