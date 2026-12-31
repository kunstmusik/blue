// Reviewed inputs and expected values. Compare these to the live TypeScript build, too.
const fixed = {
  sampleRate: 48000,
  enabled: true,
  points: [{ beat: 0, bpm: 120, curve: 'CONSTANT' }],
};
const mixed = {
  meters: [
    { bar: 5, numerator: 7, denominator: 8 },
    { bar: 3, numerator: 3, denominator: 4 },
  ],
};
const ramp = {
  enabled: true,
  points: [
    { beat: 4, bpm: 120, curve: 'CONSTANT' },
    { beat: 0, bpm: 60, curve: 'LINEAR' },
    { beat: 8, bpm: 120, curve: 'LINEAR' },
    { beat: 12, bpm: 60, curve: 'CONSTANT' },
  ],
};

const pos = (Position) => ({ Position });
const dur = (Duration) => ({ Duration });
const vectors = [];
function check(name, input, beats, seconds, frames, settings = {}, rate, smpte) {
  vectors.push({ name, settings, input, rate, expected: { beats, seconds, frames, smpte } });
}
function reject(name, input, rate) {
  vectors.push({ name, settings: {}, input, rate, expected: null });
}

check('README position', pos({ Bbt: [2, 1, 480] }), 4.5, 2.25, 108000, fixed);
check('README span', dur({ Beats: 4 }), 4, 2, 96000, fixed);
check('disabled', pos({ Beats: 3 }), 3, 3, 144000, { ...fixed, enabled: false });
check('zero span', dur({ Bbt: [0, 0, 0] }), 0, 0, 0);
check('origin', pos({ Bbt: [1, 1, 0] }), 0, 0, 0);
check('3/4 boundary', pos({ Bbt: [3, 1, 0] }), 8, 8, 352800, mixed);
check('7/8 boundary', pos({ Bbt: [5, 1, 0] }), 14, 14, 617400, mixed);
check('active beat length', pos({ Bbt: [6, 2, 480] }), 18.25, 18.25, 804825, mixed);
check('one-based sixteenth', pos({ Bbst: [5, 2, 3, 120] }), 14.8125, 14.8125, 653231, mixed);
check('zero-based sixteenth', dur({ Bbst: [1, 1, 3, 120] }), 5.875, 5.875, 259088, mixed);
check('active hundredths', pos({ Bbf: [5, 1, 50] }), 14.25, 14.25, 628425, mixed);
check('span uses first meter', dur({ Bbf: [5, 1, 50] }), 21.5, 21.5, 948150, mixed);
check('replace initial signature', dur({ Bbt: [1, 1, 480] }), 3.75, 3.75, 165375, {
  meters: [
    { bar: 1, numerator: 3, denominator: 4 },
    { bar: 1, numerator: 6, denominator: 8 },
  ],
});
check('clock position', pos({ Time: [1, 2, 3, 500] }), 7447, 3723.5, 178728000, fixed);
check('clock duration', dur({ Time: [0, 0, 0, 125] }), 0.125, 0.125, 5513);
check('sample index', pos({ Frame: 24000 }), 1, 0.5, 24000, fixed);
check('sample count', dur({ Frame: 48000 }), 2, 1, 48000, fixed);
check(
  'safe integer endpoint',
  pos({ Frame: Number.MAX_SAFE_INTEGER }),
  Number.MAX_SAFE_INTEGER,
  Number.MAX_SAFE_INTEGER,
  Number.MAX_SAFE_INTEGER,
  { sampleRate: 1 },
);
check('positive tie', pos({ Seconds: 0.25 }), 0.25, 0.25, 1, { sampleRate: 2 });
check('negative tie', pos({ Beats: -0.75 }), -0.75, -0.75, -1, { sampleRate: 2 });
check(
  'just under tie',
  dur({ Seconds: 0.49999999999999994 }),
  0.49999999999999994,
  0.49999999999999994,
  0,
  { sampleRate: 1 },
);
for (const [beats, seconds] of [
  [2, 1.75],
  [4, 3],
  [6, 4],
  [8, 5],
  [10, 6.25],
  [12, 8],
  [14, 10],
]) {
  check('ramp beat ' + beats, pos({ Beats: beats }), beats, seconds, seconds * 44100, ramp);
  check(
    'inverse ramp ' + seconds,
    dur({ Seconds: seconds }),
    beats,
    seconds,
    seconds * 44100,
    ramp,
  );
}
check('first beat anchors zero', pos({ Beats: 0 }), 0, -2.25, -99225, {
  enabled: true,
  points: [
    { beat: 2, bpm: 60, curve: 'LINEAR' },
    { beat: 6, bpm: 120, curve: 'CONSTANT' },
  ],
});
check('shallow ramp', pos({ Seconds: 60.06 }), 120.12000006012006, 60.06, 2648646, {
  enabled: true,
  points: [
    { beat: 0, bpm: 120, curve: 'LINEAR' },
    { beat: 1000, bpm: 120.000001, curve: 'CONSTANT' },
  ],
});
for (const [rate, label] of [
  ['23.976', '00:00:59:22'],
  ['24', '00:01:00:00'],
  ['25', '00:01:00:00'],
  ['29.97', '00:00:59:28'],
  ['30', '00:01:00:00'],
  ['50', '00:01:00:00'],
  ['59.94', '00:00:59:56'],
  ['60', '00:01:00:00'],
]) {
  check('display ' + rate, pos({ Seconds: 60 }), 60, 60, 2646000, {}, rate, label);
}
for (const [rate, label] of [
  ['29.97df', '00:01:00;02'],
  ['59.94df', '00:01:00;04'],
]) {
  check('drop ' + rate, pos({ Seconds: 60.06 }), 60.06, 60.06, 2648646, {}, rate, label);
  check('tenth minute ' + rate, pos({ Seconds: 600 }), 600, 600, 26460000, {}, rate, '00:10:00;00');
}
reject('zero bar', pos({ Bbt: [0, 1, 0] }));
reject('zero beat', pos({ Bbt: [1, 0, 0] }));
reject('beat out of measure', pos({ Bbt: [1, 5, 0] }));
reject('negative ticks', dur({ Bbt: [0, 0, -1] }));
reject('bad position subdivision', pos({ Bbst: [1, 1, 0, 0] }));
reject('bad duration subdivision', dur({ Bbst: [0, 0, 4, 0] }));
reject('bad hundredths', pos({ Bbf: [1, 1, 100] }));
reject('negative duration', dur({ Beats: -1 }));
reject('negative seconds', pos({ Seconds: -1 }));
reject('negative frames', dur({ Frame: -1 }));
reject('invalid minutes', pos({ Time: [0, 60, 0, 0] }));
reject('invalid milliseconds', dur({ Time: [0, 0, 0, 1000] }));
reject('unsupported drop', pos({ Seconds: 1 }), '30df');
for (const [atBeat, bbt, bbst, bbf] of [
  [0, [1, 1, 0], [1, 1, 1, 0], [1, 1, 0]],
  [7.9999, [3, 1, 0], [3, 1, 1, 0], [3, 1, 0]],
  [13.999, [4, 3, 959], [4, 3, 4, 239], [5, 1, 0]],
  [14, [5, 1, 0], [5, 1, 1, 0], [5, 1, 0]],
  [14.8125, [5, 2, 600], [5, 2, 3, 120], [5, 2, 63]],
  [18.25, [6, 2, 480], [6, 2, 3, 0], [6, 2, 50]],
]) {
  vectors.push({
    name: 'musical position ' + atBeat,
    settings: mixed,
    atBeat,
    expected: { bbt, bbst, bbf },
  });
}
vectors.push({ name: 'negative musical position', settings: mixed, atBeat: -1, expected: null });
export default vectors;
