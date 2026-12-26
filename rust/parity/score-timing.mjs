import assert from 'node:assert/strict';
import { compilePair } from './exercise.mjs';
import { referenceRequire } from './reference-build.mjs';

const { Meter, MeterMap, MeasureMeterPair, TempoMap, TempoPoint, TimePosition } =
  referenceRequire('index.js');

export function scoreTimingCases({ add, sparse, replace }) {
  const withStart = (xml, start) =>
    replace(
      xml,
      /(<soundObject type="blue.soundObject.GenericScore">\s*)<startTime type="BEATS">\s*<csoundBeats>0<\/csoundBeats>\s*<\/startTime>/,
      '$1' + start,
    );
  const points = [
    { beat: 0, bpm: 60, curve: 'LINEAR' },
    { beat: 2, bpm: 120, curve: 'CONSTANT' },
    { beat: 4, bpm: 90, curve: 'CONSTANT' },
  ];
  const entries = [
    { bar: 1, numerator: 7, denominator: 8 },
    { bar: 3, numerator: 3, denominator: 4 },
  ];
  // Use the live writer's own coordinates, including fractional beats in
  // the first bar and a later point that moves when the meter changes.
  const musical = [
    new TempoPoint(0, 60, 'LINEAR'),
    new TempoPoint(TimePosition.bbt(1, 1, 119), 120, 'LINEAR'),
    new TempoPoint(TimePosition.bbst(1, 2, 2, 60), 80.123456789, 'LINEAR'),
    new TempoPoint(TimePosition.bbf(2, 1, 25), 100, 'CONSTANT'),
  ];
  const map =
    '<timeContext><tempoMap><enabled>true</enabled>' +
    musical.map((point) => point.saveAsXML().toXml()).join('') +
    '</tempoMap></timeContext>';
  add(
    'missing typed tempo position discriminator',
    replace(
      sparse,
      '<score>',
      '<score>' + map.replace(/<timePosition type="[^"]+"/, '<timePosition'),
    ),
    { reject: true },
  );
  add(
    'beat-only tempo replacement retains fractional musical anchors',
    replace(sparse, '<score>', '<score>' + map),
    {
      scoreTimingSteps: [
        {
          type: 'replaceTempo',
          points: [
            { beat: 0, bpm: 60, curve: 'LINEAR' },
            { beat: 119 / 960, bpm: 105, curve: 'LINEAR' },
            { beat: 1.3125, bpm: 80.123456789, curve: 'LINEAR' },
            { beat: 4.25, bpm: 100, curve: 'CONSTANT' },
          ],
        },
        { type: 'replaceMeters', entries },
      ],
    },
  );
  add(
    'musical tempo positions across disabled and compound meter edits',
    replace(sparse, '<score>', '<score>' + map),
    {
      scoreTimingSteps: [
        { type: 'setTempoEnabled', enabled: false },
        { type: 'replaceMeters', entries },
        { type: 'setTempoEnabled', enabled: true },
        { type: 'replaceMeters', entries: [{ bar: 1, numerator: 3, denominator: 4 }] },
      ],
    },
  );
  add(
    'score timing edits with beat placement',
    withStart(sparse, '<startTime type="BEATS"><csoundBeats>1</csoundBeats></startTime>'),
    {
      scoreTimingSteps: [
        { type: 'replaceTempo', points },
        { type: 'replaceMeters', entries },
        { type: 'setTempoEnabled', enabled: true },
        { type: 'setTempoVisible', visible: true },
        { type: 'setTempoRowVisible', visible: false },
        { type: 'setMeterVisible', visible: false },
        {
          type: 'setRuler',
          primary: 'SMPTE',
          secondary: 'BBST',
          secondaryEnabled: true,
          frameRate: 29.97,
          dropFrame: true,
        },
        ...[23.976, 24, 25, 29.97, 30, 50, 59.94, 60].flatMap((frameRate) =>
          (frameRate === 29.97 || frameRate === 59.94 ? [false, true] : [false]).map(
            (dropFrame) => ({ type: 'setSmpteFormat', frameRate, dropFrame }),
          ),
        ),
        { type: 'setSmpteFormat', frameRate: 60, dropFrame: false },
        { type: 'replaceTempo', points },
        { type: 'replaceMeters', entries },
      ],
    },
  );
  add(
    'score timing edits with frame placement and decimal sample rate',
    withStart(
      replace(sparse, '<sampleRate>44100</sampleRate>', '<sampleRate>48000.0</sampleRate>'),
      '<startTime type="FRAME"><frameNumber>48000</frameNumber></startTime>',
    ),
    {
      scoreTimingSteps: [
        { type: 'replaceTempo', points: [{ beat: 0, bpm: 120, curve: 'CONSTANT' }] },
        { type: 'setTempoEnabled', enabled: true },
      ],
    },
  );
}

function projectTiming(project) {
  const score = project.getScore();
  const context = score.getTimeContext();
  const view = score.getTimeState();
  const tempo = context.getTempoMap();
  return {
    tempoEnabled: tempo.isEnabled(),
    tempoVisible: tempo.isVisible(),
    tempoRowVisible: view.isTempoRowVisible(),
    meterVisible: view.isMeterRowVisible(),
    tempoPoints: tempo.getTempoPoints().map(({ beat, tempo: bpm, curveType: curve }) => ({
      beat,
      bpm,
      curve,
    })),
    meters: context
      .getMeterMap()
      .getEntries()
      .map(({ measure: bar, meter: { numBeats: numerator, beatLength: denominator } }) => ({
        bar,
        numerator,
        denominator,
      })),
  };
}

function applyReferenceTiming(project, edit) {
  const score = project.getScore();
  const context = score.getTimeContext();
  const tempo = context.getTempoMap();
  switch (edit.type) {
    case 'setRuler':
    case 'setSmpteFormat': {
      const view = score.getTimeState();
      if (edit.type === 'setRuler') {
        view.setTimeDisplay(edit.primary);
        view.setSecondaryTimeDisplay(edit.secondary);
        view.setSecondaryRulerEnabled(edit.secondaryEnabled);
      }
      view.setSmpteFrameRate(edit.frameRate);
      view.setSmpteDropFrame(edit.dropFrame);
      context.setSmpteFrameRate(edit.frameRate);
      break;
    }
    case 'setTempoEnabled':
      tempo.setEnabled(edit.enabled);
      break;
    case 'setTempoVisible':
      tempo.setVisible(edit.visible);
      break;
    case 'setTempoRowVisible':
      score.getTimeState().setTempoRowVisible(edit.visible);
      break;
    case 'setMeterVisible':
      score.getTimeState().setMeterRowVisible(edit.visible);
      break;
    case 'replaceTempo': {
      const next = new TempoMap();
      next.setEnabled(tempo.isEnabled());
      next.setVisible(tempo.isVisible());
      const [first, ...rest] = edit.points;
      // The wire carries beats only. Keep the authored unit at each retained anchor.
      const positions = new Map(
        tempo.getTempoPoints().map(({ beat, position }) => [beat, position]),
      );
      const point = ({ beat, bpm, curve }) =>
        new TempoPoint(positions.get(beat) ?? beat, bpm, curve);
      next.setTempoPoint(0, point(first));
      for (const entry of rest) next.addTempoPoint(point(entry), context);
      tempo.replaceAll(next);
      tempo.recalculateBeatPositions(context);
      break;
    }
    case 'replaceMeters': {
      const next = new MeterMap();
      for (const { bar, numerator, denominator } of edit.entries) {
        next.add(new MeasureMeterPair(bar, new Meter(numerator, denominator)));
      }
      context.getMeterMap().replaceAll(next);
      tempo.recalculateBeatPositions(context);
      break;
    }
    default:
      throw new Error('Unknown score timing edit ' + edit.type);
  }
}

export function scoreTimingReference(project, edits, load) {
  // The cases use authored BEATS and FRAME placements. Neither requires
  // preserving meter-relative offsets when the meter entries change.
  const state = (p) => ({
    timing: projectTiming(p),
    xml: p.saveToString(),
    ...compilePair(p, () => p.saveToString()),
  });
  const before = state(project);
  const steps = edits.map((edit) => {
    const prior = project.saveToString();
    applyReferenceTiming(project, edit);
    const next = state(project);
    return { changed: prior !== next.xml, ...next };
  });
  const { changed: _changed, ...final } = steps.at(-1);
  assert.deepEqual(state(load(final.xml)), final);
  return { before, steps };
}
