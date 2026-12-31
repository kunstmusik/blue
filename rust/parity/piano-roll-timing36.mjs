export function pianoRollTimingCases(add, xml) {
  const snap = (enabled, value) => ({ type: 'setSnap', enabled, value });
  const ruler = {
    type: 'setRuler',
    useGlobalRuler: false,
    primaryTimeDisplay: 'BBST',
    secondaryRulerEnabled: true,
    secondaryTimeDisplay: 'SMPTE',
  };
  const inherit = { ...ruler, useGlobalRuler: true };
  const change = (op) => ({ op, timingChanged: true });

  // The example still supplies the historical numeric snap, time display, and ruler interval.
  add('placed PianoRoll timing local snap catalog', xml, {
    pianoRollSteps: [
      { op: snap(true, 'BEAT') },
      { op: snap(false, 'QUARTER'), invalid: 'snapValue' },
      change(snap(false, 'BEAT')),
      change(snap(false, 'EIGHTH_TRIPLET')),
      { op: snap(false, 'EIGHTH_TRIPLET') },
      change(snap(true, 'EIGHTH_TRIPLET')),
      ...['TEN_MS', 'FRAME', 'SAMPLE', 'AUTO'].map((value) => change(snap(true, value))),
    ],
  });
  add('placed PianoRoll timing project ruler with retained local formats', xml, {
    pianoRollSteps: [
      { op: { ...ruler, primaryTimeDisplay: 'INVALID' }, invalid: 'timeDisplay' },
      change(ruler),
      change(inherit),
      { op: inherit },
      { op: { ...inherit, secondaryTimeDisplay: 'INVALID' }, invalid: 'timeDisplay' },
    ],
  });
  add('placed PianoRoll timing return to the local ruler', xml, {
    pianoRollSteps: [change(ruler), change(inherit), change(ruler)],
  });
}
