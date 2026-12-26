// One set of XML inputs exercises both project and standalone class readers.
const object = (kind, fields = '') => `<soundObject type="${kind}">${fields}</soundObject>`;
const zak = (body) => object('blue.soundObject.ZakLineObject', body);
const frozen = (body) => object('blue.soundObject.FrozenSoundObject', body);
const line =
  '<zakline channel="7" min="-4" max="4" resolution="0.1"><points>0,0 0.5,0.75 1,1</points></zakline>';
const current =
  '<zakline version="2" channel="0" min="-1" max="1" resolution="0.5" bdresolution="0.0250" color="-2130706433" rightBound="true" endPointsLinked="true">' +
  '<linePoint x="0" y="-1"/><linePoint x="0.5" y="0"/><linePoint x="0.5" y="1"/><linePoint x="1" y="-1"/></zakline>';
const source = object(
  'GenericScore',
  '<name>Tone</name><score>  i1 0 1 440 0.1\n; &lt;stored&gt;  </score>',
);
const media =
  '<numChannels>2</numChannels><frozenWaveFileName>  mixes/A &amp; B.wav  </frozenWaveFileName>';
const numbered = zak('<zakSpace>12</zakSpace>' + line + current);

export const retainedObjects = [
  ['Zak defaults', object('ZakLineObject')],
  ['Zak ordered channels', numbered],
  [
    'Zak largest channel',
    zak('<zakSpace>2147483647</zakSpace><zakline min="0" max="1" channel="2147483647"/>'),
  ],
  ['Zak missing bounds', zak(line.replace(' min="-4"', '')), true],
  ['Zak inverted bounds', zak(line.replace('min="-4"', 'min="5"')), true],
  ['Zak invalid version', zak(current.replace('version="2"', 'version="3"')), true],
  ['Zak relative range', zak(line.replace('0.5,0.75', '0.5,1.1')), true],
  [
    'Zak descending explicit v2',
    zak(current.replace('<linePoint x="1"', '<linePoint x="0.25"')),
    true,
  ],
  [
    'Score descending explicit v2',
    object(
      'LineObject',
      '<line version="2" name="A" min="0" max="1"><linePoint x="0.5" y="0"/><linePoint x="0.25" y="1"/></line>',
    ),
    true,
  ],
  ['Zak out of order', zak(line.replace('1,1', '0.25,1')), true],
  [
    'Zak competing points',
    zak(current.replace('</zakline>', '<points>0,0</points></zakline>')),
    true,
  ],
  ['Zak missing channel', zak(line.replace(' channel="7"', '')), true],
  ['Zak duplicate channel', zak(line + line), true],
  ['Zak conflicting name', zak(line.replace('channel=', 'varName="bad" channel=')), true],
  ['Zak fractional channel', zak(line.replace('channel="7"', 'channel="1.5"')), true],
  ['Zak negative space', zak('<zakSpace>-1</zakSpace>'), true],
  ['Zak repeated space', zak('<zakSpace>1</zakSpace><zakSpace>2</zakSpace>'), true],
  ['Zak unexpected point member', zak(current.replace('x="0"', 'x="0" z="1"')), true],
  ['Frozen defaults', object('FrozenSoundObject')],
  ['Frozen filename and source', frozen(media + source)],
  ['Frozen recursive source', frozen(media + frozen(numbered))],
  [
    'Frozen legacy source',
    frozen(object('ObjectBuilder', '<name>Legacy</name><code>i1 0 1</code>')),
  ],
  [
    'Frozen timing normalization',
    frozen('<timeBehavior>3</timeBehavior><repeatPoint>2</repeatPoint>' + media),
  ],
  ['Frozen explicit fixed timing', frozen('<timeBehavior>-1</timeBehavior>' + source)],
  ['Frozen symbolic fixed timing', frozen('<timeBehavior>NOT_SUPPORTED</timeBehavior>' + source)],
  ['Frozen empty channels', frozen('<numChannels/>'), true],
  ['Frozen zero channels', frozen('<numChannels>0</numChannels>'), true],
  ['Frozen excessive channels', frozen('<numChannels>2147483648</numChannels>'), true],
  ['Frozen conflicting originals', frozen(source + source), true],
  ['Frozen nested failure', frozen(zak(line + line)), true],
  ['Frozen filename markup', frozen('<frozenWaveFileName><unsafe/></frozenWaveFileName>'), true],
  ['Frozen invalid extra', frozen('<unknown/>'), true],
];
