// Exercise the same historical payloads as nested Score objects and disk/library resources.
const fields = [
  ['name', ' Old &amp; New ', '<name> Old &amp; New </name>', '<name>Old &amp; New</name>'],
  [
    'startTime',
    '3',
    '<startTime type="BEATS"><csoundBeats>3</csoundBeats></startTime>',
    '<startTime>4</startTime>',
  ],
  [
    'duration',
    '5',
    '<subjectiveDuration type="BEATS"><csoundBeats>5</csoundBeats></subjectiveDuration>',
    '<subjectiveDuration>4</subjectiveDuration>',
  ],
  [
    'timeBehavior',
    'REPEAT_CLASSIC',
    '<timeBehavior>1</timeBehavior>',
    '<timeBehavior>3</timeBehavior>',
  ],
  [
    'backgroundColor',
    '-1',
    '<backgroundColor>4294967295</backgroundColor>',
    '<backgroundColor>0</backgroundColor>',
  ],
  [
    'defaultHeightIndex',
    '2',
    '<defaultHeightIndex>2</defaultHeightIndex>',
    '<defaultHeightIndex>1</defaultHeightIndex>',
  ],
];
const object = (attributes, children = '') =>
  `<soundObject type="PolyObject" ${attributes}>${children}</soundObject>`;
const old = '<soundObject type="PolyObject" name="Old" startTime="3" duration="5"/>';
const cases = [
  ['old', old],
  [
    'matching',
    object(
      fields.map(([key, value]) => `${key}="${value}"`).join(' '),
      fields.map(([, , child]) => child).join(''),
    ),
  ],
  ...fields.flatMap(([key, value, , conflict]) => [
    [key, object(`${key}="${value}"`)],
    ['conflicting ' + key, object(`${key}="${value}"`, conflict), true],
  ]),
  [
    'different base',
    object(
      'duration="5"',
      '<subjectiveDuration type="SECONDS"><totalSeconds>5</totalSeconds></subjectiveDuration>',
    ),
    true,
  ],
  ['numeric behavior', object('timeBehavior="2"'), true],
  ['malformed duration', object('duration="5s"'), true],
  ['out of range color', object('backgroundColor="4294967295"'), true],
  ['unknown attribute', object('future="keep"'), true],
];
export const polyResources = cases.map(([, xml, reject]) => ['soundObject', xml, reject]);
export function polyCases({ add, sparse, replace }) {
  for (const [name, xml, reject] of cases) {
    add('historical PolyObject ' + name, replace(sparse, '</soundLayer>', xml + '</soundLayer>'), {
      reject,
      compile: null,
    });
  }
  add(
    'historical PolyObject Score group',
    replace(sparse, '</score>\n</blueData>', old + '</score>\n</blueData>'),
  );
  const notes =
    '<soundLayer><soundObject type="GenericScore"><subjectiveDuration>1</subjectiveDuration><score>i1 0 1 330 0.1</score></soundObject></soundLayer>';
  const sounding = object('name="Old" startTime="3" duration="5" timeBehavior="NONE"', notes);
  add(
    'historical PolyObject placement',
    replace(sparse, '</soundLayer>', sounding + '</soundLayer>'),
  );
}
