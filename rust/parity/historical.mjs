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

// Detached Java source comparison at 3ca3f405. Include the binding ID,
// fixed value and two authored points when converting the legacy list.
const legacyEffect =
  '<effect><name>Gain</name><code>  aout1 = ain1  </code><bsbParameterList>' +
  '<parameter uniqueId="level-id" name="level" label="db" min="0" max="1" value="0.75" automationEnabled="true" resolution="0.25">' +
  '<line name="" version="2" min="0" max="1" bdresolution="0.25">' +
  '<linePoint x="0" y="0.25"/><linePoint x="1" y="0.75"/></line>' +
  '</parameter></bsbParameterList></effect>';

export const historicalResources = [
  ['effect', legacyEffect],
  ['effect', '<effect><parameterList/><bsbParameterList/></effect>', true],
  ['effect', '<effect><bsbParameterList/><parameterList/></effect>', true],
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
  const rows =
    '<patternLayer name="First" solo="true"><patternData>0101</patternData></patternLayer><patternLayer name="Second" muted="true"/>';
  for (const [version, wrapper, reject] of [
    ['2.2.9', ''],
    ['2.3.0_beta1', '<patternLayers/>'],
    ['2.3.0_dev', ''],
    ['2.3.0', '', true],
    ['2.3.1_beta1', '', true],
    ['2.2.0', '<patternLayers/><patternLayers/>', true],
    ['2.2.0', '<patternLayers><patternLayer/></patternLayers>', true],
    ['2.2.0', '<patternLayers extra="x"/>', true],
  ]) {
    const input = sparse
      .replace(
        '  </score>',
        '<patternsLayerGroup>' + wrapper + rows + '</patternsLayerGroup>  </score>',
      )
      .replace('2.10.1', version);
    test('direct pattern layers ' + version + ' ' + wrapper, input, reject);
  }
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

// The original files have no GenericScore to edit. Exercise them unchanged
// through the corpus reader, separately from the bundled example counts.
export function legacyAudioLayerCases(java, typescript) {
  const project = (groups) => `<blueData version="2.3.0"><score>${groups}</score></blueData>`;
  const legacy = (children) => `<audioLayerGroup>${children}</audioLayerGroup>`;
  const processor =
    '<noteProcessorChain><noteProcessor type="blue.noteProcessor.AddProcessor"><pfield>4</pfield><value>2</value></noteProcessor></noteProcessorChain>';
  const clip =
    '<audioClip><name>retained</name><audioFile>sample.wav</audioFile><fileStart>0.25</fileStart><subjectiveDuration type="SECONDS"><totalSeconds>5</totalSeconds></subjectiveDuration></audioClip>';
  const mixed = legacy(
    '<layer name="Direct" uniqueId=" repeat "/>' +
      '<audioLayers><layer name="Legacy" uniqueId="repeat" customHeight="120"><backgroundColor>-1024</backgroundColor>' +
      clip +
      '<parameterId>one</parameterId><parameterId>two</parameterId></layer></audioLayers>' +
      '<tracks><track name="Current" uniqueId=" current ">' +
      processor +
      clip +
      phrase +
      clip +
      '</track><audioLayer name="Transitional"/></tracks>' +
      '<audioLayer name="Last"/>',
  );
  const collision =
    '<audioLayerGroup uniqueId="held"><audioLayer uniqueId="migrated-group-1"/><layer uniqueId="held"/><layer uniqueId=" "/></audioLayerGroup>' +
    '<trackLayerGroup uniqueId="migrated-group-1"><tracks><track uniqueId="held"/><track uniqueId="migrated-track-1"/></tracks></trackLayerGroup>';
  const valid = [
    [
      'Java',
      java,
      [
        'association="java-track-1"',
        'uniqueId="java-group-1"',
        'solo="true" heightIndex="2"',
        '<audioFile>/fixtures/wind.wav</audioFile>',
        '<fadeOutType>Constant Power</fadeOutType>',
        '<looping>true</looping>',
        '<parameterId>java-param-1</parameterId>',
      ],
    ],
    [
      'TypeScript',
      typescript,
      [
        'uniqueId="ts-track-1" automationSelectedIndex="1"',
        '<fileStart>0.25</fileStart>',
        '<parameterId>ts-param-1</parameterId>',
        '<parameterId>ts-param-2</parameterId>',
        'name="Empty" muted="true"',
        'uniqueId="ts-track-2"',
      ],
    ],
    [
      'Java 2.10.3 Audio Layer writer spelling',
      typescript
        .replaceAll(/ automationSelectedIndex="\d+"/g, '')
        .replaceAll(/type="beats">(\d+)</g, 'type="BEATS"><csoundBeats>$1.0</csoundBeats><')
        .replaceAll('>LINEAR<', '>Linear<')
        .replace('</audioClip>', '<backgroundColor>-12566464</backgroundColor></audioClip>'),
      [
        'association="ts-track-1"',
        'uniqueId="ts-track-1" automationSelectedIndex="0"',
        '<fileStart>0.25</fileStart>',
        '<csoundBeats>1</csoundBeats>',
        '<csoundBeats>2</csoundBeats>',
        '<fadeInType>Linear</fadeInType>',
        '<backgroundColor>-12566464</backgroundColor>',
        '<parameterId>ts-param-1</parameterId>',
        '<parameterId>ts-param-2</parameterId>',
        'uniqueId="ts-track-2" automationSelectedIndex="-1"',
      ],
    ],
    [
      'mixed',
      project(mixed),
      [
        'name="Current"',
        'uniqueId="current"',
        'type="blue.noteProcessor.AddProcessor"',
        '<audioFile>sample.wav</audioFile>',
        'type="blue.soundObject.GenericScore"',
        '<audioFile>sample.wav</audioFile>',
        'name="Transitional"',
        'name="Legacy"',
        'customHeight="120"',
        'uniqueId="repeat"',
        '<backgroundColor>-1024</backgroundColor>',
        '<audioFile>sample.wav</audioFile>',
        '<totalSeconds>5</totalSeconds>',
        '<parameterId>one</parameterId>',
        '<parameterId>two</parameterId>',
        'name="Direct"',
        'uniqueId="migrated-track-2"',
        'name="Last"',
      ],
    ],
    [
      'reserved IDs',
      project(collision),
      [
        'uniqueId="migrated-group-2"',
        'uniqueId="migrated-track-2"',
        'uniqueId="migrated-track-3"',
        'uniqueId="migrated-track-4"',
        'uniqueId="migrated-group-1"',
        'uniqueId="held"',
        'uniqueId="migrated-track-1"',
      ],
    ],
    [
      'unlinked padded IDs',
      project('<audioLayerGroup uniqueId=" g "><audioLayer uniqueId=" t "/></audioLayerGroup>'),
      ['uniqueId="g"', 'uniqueId="t"'],
    ],
    [
      'empty',
      project(legacy('') + legacy('<audioLayers/>')),
      ['uniqueId="migrated-group-1"', 'uniqueId="migrated-group-2"'],
    ],
  ];
  const invalid = [
    '<audioLayers/><audioLayers><layer/></audioLayers>',
    '<tracks/><tracks><track/></tracks>',
    '<audioLayers extra="keep"><layer/></audioLayers>',
    '<audioLayers><unknown/></audioLayers>',
    '<layer muted="true" unknown="1"/>',
    '<audioLayer><instrument type="blue.orchestra.GenericInstrument"/></audioLayer>',
    '<layer>' + processor + '</layer>',
    '<tracks><track><noteProcessorChain><unknown/></noteProcessorChain></track></tracks>',
    '<audioLayers><audioLayer>' + clip + '<unknown/></audioLayer></audioLayers>',
  ].map((children) => project(mixed + legacy(children)));
  return { valid, invalid };
}

export function historicalReferenceCases() {
  // Java assigns ordinals to anonymous entries. TypeScript uses their
  // physical positions. Generated save IDs are never source aliases.
  const anonymous = '<soundObject type="GenericScore"/>';
  const explicit = (id) => '<soundObject type="GenericScore" objRefId="' + id + '"/>';
  const instance = (target) =>
    '<soundObject type="Instance"><soundObjectReference soundObjectLibraryID="' +
    target +
    '"/></soundObject>';
  const poly = (content) =>
    '<soundObject type="PolyObject"><soundLayer>' + content + '</soundLayer></soundObject>';
  const tracks =
    '<trackLayerGroup uniqueId="g"><tracks><track uniqueId="t"/></tracks></trackLayerGroup>';
  function project(objects, id, scope = 'score') {
    const ref = instance(id);
    let score = '';
    if (scope === 'score') score = poly(ref);
    if (scope === 'clip') score = tracks;
    if (scope === 'track')
      score = tracks.replace('<track uniqueId="t"/>', '<track uniqueId="t">' + ref + '</track>');
    if (scope === 'frozen')
      score = poly('<soundObject type="FrozenSoundObject">' + ref + '</soundObject>');
    const library =
      objects +
      (scope === 'library'
        ? poly(ref).replace('<soundObject ', '<soundObject objRefId="nest" ')
        : '');
    const live =
      scope === 'live'
        ? '<liveData><liveObjectBins columns="1" rows="1"><bin><liveObject uniqueId="cell">' +
          ref +
          '</liveObject></bin></liveObjectBins></liveData>'
        : '';
    const clip =
      scope === 'clip'
        ? '<clips version="1"><scene id="s" name="Scene" color="#abcdef"><clip id="a" groupId="g" trackId="t" mode="loop">' +
          ref +
          '</clip></scene></clips>'
        : '';
    return (
      '<blueData><soundObjectLibrary>' +
      library +
      '</soundObjectLibrary>' +
      live +
      '<score>' +
      score +
      '</score>' +
      clip +
      '</blueData>'
    );
  }
  const mixed = explicit('first') + anonymous;
  const physical = project(mixed, '1');
  const wrap = project(
    anonymous +
      anonymous +
      ['lib_9007199254740989', 'lib_9007199254740991', 'lib_9007199254740992', 'lib_0']
        .map(explicit)
        .join(''),
    '1',
  );
  const nested = project(mixed, '1', 'library').replace(
    '</soundObjectLibrary>',
    anonymous + '</soundObjectLibrary>',
  );
  const positive = [
    nested,
    project(anonymous, '0'),
    project(explicit('lib_0'), 'lib_0'),
    project(anonymous, '0', 'track'),
    project(anonymous, '0', 'frozen'),
    physical,
    wrap,
  ];
  const javaOnly = project(mixed, '0');
  const invalid = [
    ...['score', 'library', 'live', 'clip', 'track', 'frozen'].map((scope) =>
      project(anonymous, 'lib_0', scope),
    ),
    project(explicit('lib_7') + anonymous, 'lib_8'),
    wrap.replace('soundObjectLibraryID="1"', 'soundObjectLibraryID="lib_1"'),
    project(mixed + anonymous, '1'),
    nested.replace('<score></score>', '<score>' + poly(instance('1')) + '</score>'),
    project(explicit('0') + anonymous, '0'),
    // Java has already linked the nested Instance when the last key is written.
    project(mixed, '0', 'library')
      .replace('</soundObjectLibrary>', explicit('0') + '</soundObjectLibrary>')
      .replaceAll('type="', 'type="blue.soundObject.'),
  ];
  const conflicts = [
    [project(anonymous + explicit('0'), '0'), 1],
    [project(explicit('1') + anonymous, '1'), 2],
  ];
  return { positive, wrap, physical, javaOnly, invalid, conflicts, nested };
}
