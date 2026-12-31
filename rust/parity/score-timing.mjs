import assert from 'node:assert/strict';
import { compilePair } from './exercise.mjs';
import { referenceRequire } from './reference-build.mjs';

const {
  Meter,
  MeterMap,
  MeasureMeterPair,
  TempoMap,
  TempoPoint,
  TimeBase,
  TimeDuration,
  TimePosition,
  beatsToDuration,
  beatsToTimePosition,
} = referenceRequire('index.js');

export function scoreTimingCases({ add, sparse, replace }) {
  const withStart = (xml, start) =>
    replace(
      xml,
      /(<soundObject type="blue.soundObject.GenericScore">\s*)<startTime type="BEATS">\s*<csoundBeats>0<\/csoundBeats>\s*<\/startTime>/,
      '$1' + start,
    );
  // Both source bars span three quarter notes. The same phrase starts at
  // beat 3.75, lasts 4.25 and repeats every 1.25, in different authored units.
  for (const [numerator, denominator, entries] of [
    [
      3,
      4,
      [
        { bar: 1, numerator: 7, denominator: 8 },
        { bar: 2, numerator: 4, denominator: 4 },
      ],
    ],
    [6, 8, [{ bar: 1, numerator: 4, denominator: 4 }]],
  ]) {
    const context =
      '<timeContext><meterMap><measureMeterPair><measureNumber>1</measureNumber>' +
      `<meter><numBeats>${numerator}</numBeats><beatLength>${denominator}</beatLength></meter>` +
      '</measureMeterPair></meterMap></timeContext>';
    const eighths = denominator === 8;
    const phrase =
      `<startTime type="BBF"><bar>2</bar><beat>${eighths ? 2 : 1}</beat>` +
      `<fraction>${eighths ? 50 : 75}</fraction></startTime>` +
      `<subjectiveDuration type="BBST"><bars>1</bars><beats>${eighths ? 2 : 1}</beats>` +
      `<sixteenth>${eighths ? 2 : 1}</sixteenth><ticks>0</ticks></subjectiveDuration>` +
      `<repeatPoint type="BBT"><bars>0</bars><beats>${eighths ? 2 : 1}</beats>` +
      `<ticks>${eighths ? 480 : 240}</ticks></repeatPoint>`;
    const xml = replace(
      replace(sparse, '<score>', '<score>' + context),
      /(<soundObject type="blue.soundObject.GenericScore">\s*)<startTime[\s\S]*?<\/subjectiveDuration>/,
      '$1' + phrase + '<timeBehavior>3</timeBehavior>',
    );
    const from = `${numerator}/${denominator}`;
    const to = `${entries[0].numerator}/${entries[0].denominator}`;
    add(`meter placement from ${from} to ${to}`, xml, {
      scoreTimingSteps: [{ type: 'replaceMeters', entries }],
    });
  }
  for (const [numerator, denominator] of [
    [7, 8],
    [4, 4],
  ]) {
    const xml = replace(
      withStart(sparse, '<startTime type="BEATS"><csoundBeats>3.75</csoundBeats></startTime>'),
      /(<soundObject type="blue.soundObject.GenericScore">[\s\S]*?)<subjectiveDuration[\s\S]*?<\/subjectiveDuration>/,
      '$1<subjectiveDuration type="BBT"><bars>0</bars><beats>3</beats><ticks>0</ticks></subjectiveDuration>',
    );
    add(`meter duration fallback with onset in ${numerator}/${denominator}`, xml, {
      scoreTimingSteps: [
        {
          type: 'replaceMeters',
          entries: [
            { bar: 1, numerator: 3, denominator: 4 },
            { bar: 2, numerator, denominator },
          ],
        },
      ],
    });
  }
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
      // Exercise the live data conversions used by Electron's patch-score-time.ts.
      // In these fixtures only the first phrase carries musical placement units.
      const phrase = score[0][0][0];
      const musical = phrase.getStartTime().getTimeBase() === TimeBase.BBF;
      const duration = phrase.getSubjectiveDuration();
      const bbtSpan = duration.getTimeBase() === TimeBase.BBT;
      const onset = phrase.getStartTime().toBeats(context);
      const length = duration.toBeats(context);
      const placement = musical && [
        phrase.getStartTime().toBeats(context),
        phrase.getSubjectiveDuration().toBeats(context),
        phrase.getRepeatPoint().toBeats(context),
      ];
      const next = new MeterMap();
      for (const { bar, numerator, denominator } of edit.entries) {
        next.add(new MeasureMeterPair(bar, new Meter(numerator, denominator)));
      }
      context.getMeterMap().replaceAll(next);
      tempo.recalculateBeatPositions(context);
      if (bbtSpan) {
        assert.deepEqual([onset, length], [3.75, 3]);
        const meter = context.getMeterMap().getMeterAtBeat(onset);
        const candidate = TimeDuration.bbt(0, length / meter.getBeatScale(), 0);
        phrase.setSubjectiveDuration(
          candidate.toBeats(context) === length
            ? candidate
            : beatsToDuration(length, TimeBase.BBT, context),
        );
      }
      if (placement) {
        assert.deepEqual(placement, [3.75, 4.25, 1.25]);
        const [start, span, period] = placement;
        // The 4/4 onset candidate in the mixed map decodes against 7/8.
        // Electron falls back to the first meter for both spans in this case.
        phrase.setStartTime(beatsToTimePosition(start, TimeBase.BBF, context));
        phrase.setSubjectiveDuration(beatsToDuration(span, TimeBase.BBST, context));
        phrase.setRepeatPoint(beatsToDuration(period, TimeBase.BBT, context));
      }
      break;
    }
    default:
      throw new Error('Unknown score timing edit ' + edit.type);
  }
}

export function scoreTimingReference(project, edits, load) {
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
