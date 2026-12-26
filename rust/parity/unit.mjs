const unit = (name, type, fields) => `<${name} type="${type}">${fields}</${name}>`;
const beats = '<csoundBeats>2.5</csoundBeats>';
const frame = '<frameNumber>123</frameNumber>';
const clock =
  '<hours>1</hours><minutes>2</minutes><seconds>3</seconds><milliseconds>4</milliseconds>';
const start = unit('startTimeUnit', 'BeatTime', beats);
const duration = unit('durationUnit', 'BeatTime', beats);
const interval = unit('subjectiveDurationUnit', 'BeatTime', beats);
const cases = [];
for (const [type, fields] of [
  ['BeatTime', beats],
  ['TimeValue', clock],
  ['FrameValue', frame],
]) {
  for (const name of ['durationUnit', 'subjectiveDurationUnit']) {
    cases.push([type + ' ' + name, unit('startTimeUnit', type, fields) + unit(name, type, fields)]);
  }
}
cases.push(
  ['duration count', unit('durationUnit', 'FrameValue', '<frameCount>123</frameCount>')],
  [
    'matching all',
    '<startTime>2.5</startTime>' +
      unit('startTimePosition', 'BEATS', beats) +
      start +
      '<subjectiveDuration>2.5</subjectiveDuration>' +
      unit('subjectiveDurationTD', 'BEATS', beats) +
      duration +
      interval,
  ],
  [
    'measure',
    unit(
      'startTimeUnit',
      'MeasureBeatsTime',
      '<measureNumber>1</measureNumber><beatNumber>1.5</beatNumber>',
    ),
    true,
  ],
  ['SMPTE', unit('durationUnit', 'SMPTEValue', clock), true],
  ['modern token', unit('subjectiveDurationUnit', 'BEATS', beats), true],
  ['nested', '<startTimeUnit>' + unit('timeUnit', 'BeatTime', beats) + '</startTimeUnit>', true],
  ['duration conflict', duration + interval.replace('2.5', '2'), true],
  ['start conflict', start + '<startTime>3</startTime>', true],
  [
    'distinct base',
    duration + unit('subjectiveDurationTD', 'SECONDS', '<totalSeconds>2.5</totalSeconds>'),
    true,
  ],
);
const fixtures = cases.map(([name, fields, reject]) => [
  name,
  `<soundObject type="GenericScore">${fields}<score>i1 0 1 440</score></soundObject>`,
  reject,
]);
export const unitResources = fixtures.map(([, xml, reject]) => ['soundObject', xml, reject]);
export function unitCases({ add, sparse }) {
  for (const [name, xml, reject] of fixtures) {
    add('historical direct unit ' + name, sparse.replace('</soundLayer>', xml + '</soundLayer>'), {
      reject,
      compile: null,
    });
  }
}
