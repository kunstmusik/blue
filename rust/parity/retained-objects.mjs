import assert from 'node:assert/strict';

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

const csd = (body) => object('CSDSoundObject', body);
const payload =
  '<csdText>  &lt;CsoundSynthesizer&gt;\n\t; A &amp; B\n\n&lt;/CsoundSynthesizer&gt;  </csdText>';
export const embeddedCsd = object(
  'blue.soundObject.CSDSoundObject',
  '<name>  Document  </name><backgroundColor>4294967295</backgroundColor>' +
    '<startTime type="FRAME"><frameNumber>480</frameNumber></startTime>' +
    '<subjectiveDuration type="FRAME"><frameCount>960</frameCount></subjectiveDuration>' +
    '<timeBehavior>REPEAT</timeBehavior><repeatPoint type="FRAME"><frameCount>240</frameCount></repeatPoint>' +
    '<noteProcessorChain><noteProcessor type="blue.noteProcessor.SwitchProcessor"><pfield1>4</pfield1><pfield2>5</pfield2></noteProcessor></noteProcessorChain>' +
    payload,
);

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
  ['CSD defaults', csd('')],
  ['CSD typed fields', embeddedCsd],
  [
    'CSD plain timing',
    csd('<startTime>1</startTime><subjectiveDuration>2</subjectiveDuration>' + payload),
  ],
  ['CSD nested', object('PolyObject', '<soundLayer>' + embeddedCsd + '</soundLayer>')],
  ['CSD duplicate payload', csd(payload + payload), true],
  ['CSD markup', csd('<csdText><CsoundSynthesizer/></csdText>'), true],
  ['CSD payload attribute', csd('<csdText source="file"/>'), true],
  ['CSD unknown field', csd(payload + '<score/>'), true],
  ['CSD conflicting start', embeddedCsd.replace('<name>', '<startTime>3</startTime><name>'), true],
  ['CSD foreign type', object('other.CSDSoundObject', payload), true],
];

// In Electron the unsupported sentinel drops both fields, then returns
// with different timing on the next save. Do not publish this lossy form.
export async function checkEmbeddedCsdTiming({ page, rust, readProjectXml }) {
  const project = (behavior) =>
    '<blueData version="2.10.1"><soundObjectLibrary><soundObject type="CSDSoundObject" objRefId="doc"><timeBehavior>' +
    behavior +
    '</timeBehavior><repeatPoint>1</repeatPoint><csdText>; inert</csdText></soundObject></soundObjectLibrary></blueData>';
  const invalid = ['-1', 'NOT_SUPPORTED'].map(project);
  const library = (xml) => xml.match(/<soundObjectLibrary>[\s\S]*?<\/soundObjectLibrary>/)[0];
  for (const xml of invalid) {
    const first = readProjectXml(xml).value.saveToString();
    const second = readProjectXml(first).value.saveToString();
    assert.doesNotMatch(library(first), /<timeBehavior>|<repeatPoint>/);
    assert.match(library(second), /<timeBehavior>0<\/timeBehavior>/);
    assert.match(library(second), /<repeatPoint>-1\.0<\/repeatPoint>/);
    const { report } = await rust(xml, undefined, page);
    assert.equal(report.ok, false);
    assert.equal(
      report.diagnostics.at(-1).path,
      '/blueData/soundObjectLibrary[1]/soundObject[1]/timeBehavior[1]',
    );
  }
  return { initial: project('0'), invalid };
}
