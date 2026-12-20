// These inputs are intentionally small. Every supported project exercises
// XML, edit, undo, reload, realtime and disk generation against live TypeScript.
const fields = '<timeUnit>5</timeUnit><snapValue>0</snapValue><pixelSecond>200</pixelSecond>';
const phrase =
  '<soundObject type="blue.soundObject.GenericScore"><score>i1 0 2 440 0.2</score></soundObject>';
const group = `<soundObject type="blue.soundObject.PolyObject"><heightIndex>2</heightIndex>${fields}<soundLayer>${phrase}</soundLayer></soundObject>`;
const roll =
  '<soundObject type="blue.soundObject.PianoRoll"><timeUnit>10</timeUnit><snapValue>0.5</snapValue><timeDisplay>0</timeDisplay><pixelSecond>128</pixelSecond></soundObject>';
// SL-H10 is local to PianoRoll. Distinguish a retained tuning from 12TET defaults.
const tuning =
  '<scale><scaleName>Study</scaleName><baseFrequency>200</baseFrequency><octave>3</octave><ratios><ratio>1</ratio><ratio>1.5</ratio></ratios></scale>';
const scaleCases = [
  ['invalid pixel size before placeholder', '<pixelSecond>0</pixelSecond><scale/>' + tuning, true],
  ['single empty', '<scale/>'],
  ['single populated', tuning],
  ['placeholder', '<scale/>' + tuning],
  ['blank first', '<scale> \t\n\uFEFF</scale>' + tuning],
  ['authored first', tuning + tuning, true],
  ['reversed', tuning + '<scale/>', true],
  ['two empty', '<scale/><scale/>', true],
  ['first with attributes', '<scale name="saved"/>' + tuning, true],
  ['first with text', '<scale>saved</scale>' + tuning, true],
  ['first with a child', '<scale><scaleName/></scale>' + tuning, true],
  ['third scale', '<scale/>' + tuning + '<scale/>', true],
  ['invalid ratios', '<scale/><scale><ratios/></scale>', true],
].map(([name, scales, reject]) => [
  name,
  `<soundObject type="blue.soundObject.PianoRoll"><subjectiveDuration>1</subjectiveDuration>${scales}<noteTemplate>i1 &lt;START&gt; &lt;DUR&gt; &lt;FREQ&gt; 0.2</noteTemplate><pianoNote><scaleDegree>1</scaleDegree></pianoNote></soundObject>`,
  reject,
]);

export const historicalResources = [
  ['soundObject', group],
  ['soundObject', group.replace('<timeUnit>', '<timeState/><timeUnit>'), true],
  ['soundObject', group.replace('>5<', '>-1<'), true],
  ['soundObject', roll],
  ['soundObject', roll.replace('>10<', '>0<'), true],
  ...scaleCases.map(([, xml, reject]) => ['soundObject', xml, reject]),
];

export function historicalCases({ add, sparse }) {
  const test = (name, xml, reject = false) => add('historical ' + name, xml, { reject });
  for (const [name, xml, reject] of scaleCases) {
    test('PianoRoll scale ' + name, sparse.replace('</soundLayer>', xml + '</soundLayer>'), reject);
  }
  const score = (data) => sparse.replace('<score>', '<score>' + data);
  const poly = (data) => sparse.replace('<startTime ', data + '<startTime ');
  const tempo =
    '<tempo><enabled>false</enabled><visible>true</visible><line min="60" max="180"><points>0,0.25 4,0.5</points></line></tempo>';
  const current =
    '<timeContext><tempoMap><enabled>false</enabled><visible>true</visible><beatTempoPair beat="0" tempo="90"/><beatTempoPair><beat>4</beat><tempo>120</tempo></beatTempoPair></tempoMap></timeContext>';
  const old = poly(fields.replace('>0<', '>0.33<'))
    .replace('2.10.1', '2.2.0')
    .replace('  <score>\n', tempo)
    .replace('  </score>', '');
  test('root tempo and inline state', old);
  test('empty tempo', score('<tempo/>'));
  test('disabled tempo', score(tempo));
  test(
    'absolute ramp',
    score(
      '<tempo><enabled>true</enabled><line min="40" max="180" version="2" bdresolution="0.001"><linePoint x="0" y="72"/><linePoint x="4" y="128"/></line></tempo>',
    ),
  );
  test('matching sources', score(current).replace('<score>', tempo + '<score>'));
  test('conflicting sources', score(tempo + current.replace('120', '121')), true);
  test('competing tempo owners', score(tempo).replace('<score>', tempo + '<score>'), true);
  test('duplicate beat', score(tempo.replace('4,', '0,')), true);
  test('invalid coordinate', score(tempo.replace('0.25', '1.25')), true);
  test('zero snap', score('<timeState>' + fields + '</timeState>'));
  test('invalid ruler', score('<timeState><timeUnit>2147483648</timeUnit></timeState>'), true);
  test(
    'inconsistent zoom',
    score(
      '<timeState><pixelSecond>200</pixelSecond><zoomIterations>31</zoomIterations></timeState>',
    ),
    true,
  );
  test('inline object', poly(fields));
  test('mixed object states', poly('<timeState/>' + fields), true);
  const v1 = poly('<heightIndex>2</heightIndex>');
  test('shared height', v1);
  test(
    'versioned shared height',
    poly(
      '<heightIndex version="2">2</heightIndex><defaultHeightIndex>2</defaultHeightIndex>',
    ).replace('<soundLayer ', '<soundLayer customHeight="120" heightIndex="2" '),
  );
  test('versionless zero height', poly('<heightIndex>0</heightIndex>'));
  test('bad height version', poly('<heightIndex version="3">1</heightIndex>'), true);
  test('negative height', poly('<heightIndex version="2">-1</heightIndex>'), true);
  test('malformed height', poly('<heightIndex>2.0</heightIndex>'), true);
  test('competing layer height', v1.replace('<soundLayer ', '<soundLayer heightIndex="2" '), true);
  test(
    'competing default height',
    v1.replace('<heightIndex>', '<defaultHeightIndex>2</defaultHeightIndex><heightIndex>'),
    true,
  );
  const retired = sparse.replace(
    '</projectProperties>',
    '<csladspaSettings><name/><maker/><uniqueId>0</uniqueId><copyright/><portDefinitionList/><enabled>false</enabled></csladspaSettings></projectProperties>',
  );
  test('inactive LADSPA', retired);
  test('enabled LADSPA', retired.replace('<enabled>false', '<enabled>true'), true);
  test('populated LADSPA', retired.replace('<maker/>', '<maker>studio</maker>'), true);
}
